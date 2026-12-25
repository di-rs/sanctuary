import type { IBufferLine, IMarker, Terminal } from "@xterm/xterm";

export interface Draft {
  text: string;
  ready: boolean;
}
// Shish suggests the rest of a line from its history in dim italics after the cursor.
function suggestionStart(line: IBufferLine, from: number): number | undefined {
  for (let column = from; column < line.length; column++) {
    const cell = line.getCell(column);
    if (cell?.isDim() && cell.isItalic()) return column;
  }
  return undefined;
}
// The sandbox emits prompt boundaries. Read the echoed input line, not a
// second keystroke model: history, completion, cursor edits and paste stay aligned.
export function watchDraft(terminal: Terminal, changed: (draft: Draft) => void) {
  let marker: IMarker | undefined;
  let column = 0;
  let active = false;
  const publish = () => {
    const buffer = terminal.buffer.active;
    if (!active || !marker || marker.isDisposed || buffer.type !== "normal") {
      changed({ text: "", ready: false });
      return;
    }
    let end = marker.line;
    while (buffer.getLine(end + 1)?.isWrapped) end++;
    if (end - marker.line > 32) {
      changed({ text: "", ready: false });
      return;
    }
    let text = "";
    for (let row = marker.line; row <= end; row++) {
      const line = buffer.getLine(row);
      if (!line) continue;
      const start = row === marker.line ? column : 0;
      const suggestion = suggestionStart(line, start);
      text += line.translateToString(row === end && suggestion === undefined, start, suggestion);
      if (suggestion !== undefined) break;
    }
    changed({ text, ready: true });
  };
  const boundaries = terminal.parser.registerOscHandler(133, (data) => {
    if (data === "B") {
      marker?.dispose();
      marker = terminal.registerMarker(0);
      column = terminal.buffer.active.cursorX;
      active = true;
    } else if (data === "A" || data === "C") active = false;
    return false;
  });
  const parsed = terminal.onWriteParsed(publish);
  return {
    invalidate() {
      active = false;
      publish();
    },
    dispose() {
      boundaries.dispose();
      parsed.dispose();
      marker?.dispose();
    },
  };
}
