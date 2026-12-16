// Written by VibeRemote. Lets a game pad answer the approval questions of DeepSeek Harness.
// DSH asks `approval/request` only when a person has to decide. Whenever anything is missing here, `next()` hands the
// question to DSH's own prompt; only a press on the pad ever allows something.
import { readFileSync } from 'node:fs'
import { request } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'

export const name = 'vibe-remote-approval'

/** Longer than the longest wait the app allows. */
const TIMEOUT = 310_000
const TITLES = { bash: '运行命令', pwsh: '运行命令', run_code: '运行代码', write: '写入文件', edit: '修改文件', apply_patch: '修改文件', str_replace_editor: '修改文件' }
/** These need an answer or a read-through, not a yes or no. */
const NOT_FOR_THE_PAD = ['ask_user_question', 'exit_plan_mode']

export function apply(ctx) {
  // Ahead of DSH's own prompt, which would otherwise claim the question first.
  ctx.on('approval/request', async (req, next) => {
    const decision = await decide(req).catch(() => 'none')
    if (decision === 'allow') return 'allowed-once'
    if (decision === 'deny') return 'rejected'
    return next()
  }, { prepend: true })
}

async function decide(req) {
  const body = await describe(req)
  return body ? ask(body, req.signal) : 'none'
}

/** What DSH wants to do, in words for the overlay. The question itself only names the call, so look it up in the log. */
async function describe({ agent, toolName, callId, reason }) {
  if (NOT_FOR_THE_PAD.includes(toolName)) return null
  const { session } = agent
  let args
  if (callId !== undefined) {
    const events = await (session.readEvents?.() ?? session.snapshotEvents())
    args = argumentsOf(events, callId)
    // Nobody should allow a call without seeing it.
    if (args === undefined) return null
  }
  const detail = [reason, args === undefined ? '' : show(args)].filter(Boolean).join('\n\n')
  if (!detail) return null
  const project = String(session.header?.cwd ?? '').split(/[/\\]/).filter(Boolean).pop() ?? ''
  return { agent: 'DeepSeek', project, title: TITLES[toolName] ?? `使用 ${toolName}`, detail }
}

function argumentsOf(events, callId) {
  for (let i = events.length - 1; i >= 0; i--) {
    const { type, data } = events[i]
    if (type === 'tool/call' && data.callId === callId) return parse(data.arguments)
    if (type === 'tool/ptc-dispatch-start' && data.subCallId === callId) return parse(data.arguments)
  }
}

function parse(value) {
  if (typeof value !== 'string') return value
  try {
    return JSON.parse(value)
  } catch {
    return value
  }
}

/** The command alone when that says everything; otherwise all arguments. */
function show(args) {
  if (args === null || typeof args !== 'object') return String(args)
  if (typeof args.command === 'string') return args.workdir ? `${args.command}\n\n目录：${args.workdir}` : args.command
  if (typeof args.input === 'string' && Object.keys(args).length === 1) return args.input
  return JSON.stringify(args, null, 2)
}

/** Plain `node:http` without the shared agent, so proxy settings cannot get in the way. */
function ask(body, signal) {
  const file = join(process.env.VIBE_REMOTE_HOME || join(homedir(), '.vibe-remote'), 'bridge.json')
  const { port, token } = JSON.parse(readFileSync(file, 'utf8'))
  const text = JSON.stringify(body)
  const headers = { authorization: `Bearer ${token}`, 'content-type': 'application/json', 'content-length': Buffer.byteLength(text) }
  return new Promise((resolve, reject) => {
    // Aborting hangs up, and the question disappears from the screen.
    const call = request({ host: '127.0.0.1', port, path: '/v1/approvals', method: 'POST', headers, agent: false, signal }, (reply) => {
      let answer = ''
      reply.setEncoding('utf8')
      reply.on('data', (chunk) => { answer += chunk })
      reply.on('error', reject)
      reply.on('end', () => {
        try {
          resolve(reply.statusCode === 200 ? JSON.parse(answer).decision : 'none')
        } catch (error) {
          reject(error)
        }
      })
    })
    call.setTimeout(TIMEOUT, () => call.destroy(new Error('timeout')))
    call.on('error', reject)
    call.end(text)
  })
}
