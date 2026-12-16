import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, test } from "vitest";
import { apply } from "./dsh-approval.mjs";

let listener, home, asked, reply;

const server = createServer((req, res) => {
  let text = "";
  req.on("data", (c) => (text += c));
  req.on("end", () => {
    asked.push({ auth: req.headers.authorization, body: JSON.parse(text) });
    reply(res, req);
  });
});
const decision = (d) => (res) => void res.end(JSON.stringify({ decision: d }));
const own = async () => "own prompt";
const events = [
  { type: "tool/call", data: { callId: "1", name: "bash", arguments: '{"description":"d","command":"npm test"}' } },
  { type: "tool/ptc-dispatch-start", data: { subCallId: "1:ptc:0", name: "write", arguments: { file_path: "/etc/hosts", content: "x" } } },
];
const question = (change = {}) => ({
  toolName: "bash", callId: "1", reason: "needs network",
  agent: { session: { header: { cwd: "/home/me/demo/" }, readEvents: async () => events } }, ...change,
});

beforeEach(async () => {
  asked = [];
  reply = decision("none");
  home = mkdtempSync(join(tmpdir(), "vibe-remote-"));
  process.env.VIBE_REMOTE_HOME = home;
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  writeFileSync(join(home, "bridge.json"), JSON.stringify({ port: server.address().port, token: "t", pid: 1 }));
  apply({ on: (event, l, options) => {
    expect([event, options]).toEqual(["approval/request", { prepend: true }]);
    listener = l;
  } });
});
afterEach(async () => {
  server.closeAllConnections();
  await new Promise((done) => server.close(done));
  delete process.env.VIBE_REMOTE_HOME;
  rmSync(home, { recursive: true });
});

test("the pad allows and denies", async () => {
  reply = decision("allow");
  expect(await listener(question(), own)).toBe("allowed-once");
  expect(asked[0]).toEqual({ auth: "Bearer t", body: { agent: "DeepSeek", project: "demo", title: "运行命令", detail: "needs network\n\nnpm test" } });
  reply = decision("deny");
  expect(await listener(question(), own)).toBe("rejected");
});

test("shows calls made from code", async () => {
  await listener(question({ toolName: "write", callId: "1:ptc:0" }), own);
  expect(asked[0].body.title).toBe("写入文件");
  expect(asked[0].body.detail).toContain("/etc/hosts");
});

test("anything else leaves it to DSH", async () => {
  expect(await listener(question(), own)).toBe("own prompt");
  reply = (res) => void res.writeHead(401).end('{"decision":"allow"}');
  expect(await listener(question(), own)).toBe("own prompt");
  reply = (res) => void res.end("nonsense");
  expect(await listener(question(), own)).toBe("own prompt");
  reply = (_, req) => void req.socket.destroy();
  expect(await listener(question(), own)).toBe("own prompt");
  rmSync(join(home, "bridge.json"));
  expect(await listener(question(), own)).toBe("own prompt");
});

test("does not ask about what cannot be shown or needs more than a yes", async () => {
  reply = decision("allow");
  expect(await listener(question({ callId: "unknown" }), own)).toBe("own prompt");
  expect(await listener(question({ callId: undefined, reason: undefined }), own)).toBe("own prompt");
  expect(await listener(question({ toolName: "exit_plan_mode" }), own)).toBe("own prompt");
  expect(asked).toEqual([]);
});

test("hangs up when DSH withdraws the question", async () => {
  const abort = new AbortController();
  let gone;
  const hungUp = new Promise((done) => (gone = done));
  reply = (res) => {
    res.on("close", gone);
    abort.abort();
  };
  expect(await listener(question({ signal: abort.signal }), own)).toBe("own prompt");
  await hungUp;
});
