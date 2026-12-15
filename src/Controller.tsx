import type { ReactNode } from "react";
import { CONTROLS } from "./labels";
import type { Control, Status, StickSide } from "./types";

export type Target = Control | StickSide;

interface Props {
  status: Status;
  selected: Target;
  bound: (c: Target) => boolean;
  onSelect: (c: Target) => void;
}

/** The pad seen from the front. Everything on it can be clicked, and lights up when used. */
export function Controller({ status, selected, bound, onSelect }: Props) {
  const down = new Set(status.pressed);
  const part = (target: Target, label: string, on: boolean, children: ReactNode) => (
    <g
      key={target}
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-pressed={selected === target}
      className={["part", on && "on", selected === target && "selected", bound(target) && "bound"].filter(Boolean).join(" ")}
      onClick={() => onSelect(target)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect(target);
        }
      }}
    >
      <title>{label}</title>
      {children}
    </g>
  );
  const button = (c: Control, shape: ReactNode, text?: [number, number, string]) =>
    part(c, CONTROLS[c], down.has(c), <>{shape}{text && <text x={text[0]} y={text[1]}>{text[2]}</text>}</>);
  const round = (c: Control, x: number, y: number, r: number, text: string) => button(c, <circle cx={x} cy={y} r={r} />, [x, y, text]);

  const stick = (side: StickSide, click: Control, x: number, y: number, ax: number, ay: number) => {
    const [dx, dy] = [(ax / 100) * 15, (-ay / 100) * 15];
    return (
      <g key={side}>
        {part(side, side === "left_stick" ? "左摇杆" : "右摇杆", Math.hypot(ax, ay) > 25, <circle cx={x} cy={y} r={47} className="well" />)}
        <g transform={`translate(${dx} ${dy})`}>{button(click, <circle cx={x} cy={y} r={28} />, [x, y, click === "ls_click" ? "L" : "R"])}</g>
      </g>
    );
  };
  const trigger = (c: "lt" | "rt", x: number, value: number) =>
    button(c, <><rect x={x} y={14} width={92} height={38} rx={14} /><rect x={x + 10} y={44} width={72 * Math.min(1, value / 100)} height={3} rx={1.5} className="level" /></>, [x + 46, 31, c.toUpperCase()]);

  const [lx, ly, rx, ry, lt, rt] = status.axes;
  return (
    <svg className="pad" viewBox="0 0 640 400" aria-label="手柄示意图">
      {trigger("lt", 118, lt)}
      {trigger("rt", 430, rt)}
      {button("lb", <rect x={104} y={60} width={120} height={30} rx={13} />, [164, 75, "LB"])}
      {button("rb", <rect x={416} y={60} width={120} height={30} rx={13} />, [476, 75, "RB"])}
      <path
        className="body"
        d="M176 98h288c52 0 84 26 100 78 18 58 34 118 30 160-3 38-38 50-64 26-25-23-46-56-78-70-18-8-246-8-264 0-32 14-53 47-78 70-26 24-61 12-64-26-4-42 12-102 30-160 16-52 48-78 100-78z"
      />
      {stick("left_stick", "ls_click", 172, 168, lx, ly)}
      {stick("right_stick", "rs_click", 396, 242, rx, ry)}
      {button("dpad_up", <path d="M228 198h32v26l-16 14-16-14z" />)}
      {button("dpad_down", <path d="M228 290h32v-26l-16-14-16 14z" />)}
      {button("dpad_left", <path d="M198 228h26l14 16-14 16h-26z" />)}
      {button("dpad_right", <path d="M290 228h-26l-14 16 14 16h26z" />)}
      {button("back", <rect x={262} y={150} width={42} height={22} rx={11} />)}
      {button("start", <rect x={336} y={150} width={42} height={22} rx={11} />)}
      <text className="hint" x={283} y={188}>Back</text>
      <text className="hint" x={357} y={188}>Start</text>
      {round("y", 468, 130, 20, "Y")}
      {round("x", 430, 168, 20, "X")}
      {round("b", 506, 168, 20, "B")}
      {round("a", 468, 206, 20, "A")}
    </svg>
  );
}
