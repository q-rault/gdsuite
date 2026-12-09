import type { ReactNode } from 'react';

/**
 * GDScript colored as in Godot's script editor (its default dark theme):
 * enough for the Playground, where the text is also checked for real. Not a
 * parser: a token is guessed from its look.
 */
export const GODOT_COLORS = {
  background: '#1d2229',
  gutter: '#1d2229',
  text: '#cdcfd2',
  lineNumber: '#cdcfd280',
  currentLine: '#ffffff12',
  keyword: '#ff7085',
  controlFlow: '#ff8ccc',
  type: '#42ffc2',
  userType: '#c7ffed',
  string: '#ffeda1',
  number: '#a1ffe0',
  comment: '#cdcfd280',
  docComment: '#99b3cccc',
  function: '#57b3ff',
  annotation: '#ffb373',
  symbol: '#abc9ff',
  nodePath: '#63c259',
  error: '#ff786b',
  errorLine: '#ff786b2e',
  warning: '#ffdd65',
  panel: '#21262e',
  border: '#ffffff1a',
};

const KEYWORDS = new Set([
  'extends', 'class_name', 'class', 'func', 'static', 'var', 'const', 'signal', 'enum', 'self',
  'super', 'true', 'false', 'null', 'and', 'or', 'not', 'in', 'is', 'as', 'await', 'void',
  'preload', 'PI', 'TAU', 'INF', 'NAN',
]);
const CONTROL_FLOW = new Set([
  'if', 'elif', 'else', 'for', 'while', 'match', 'when', 'break', 'continue', 'pass', 'return',
]);
const BUILTIN_TYPES = new Set([
  'bool', 'int', 'float', 'String', 'StringName', 'NodePath', 'Vector2', 'Vector2i', 'Vector3',
  'Vector3i', 'Vector4', 'Vector4i', 'Rect2', 'Rect2i', 'Transform2D', 'Transform3D', 'Basis',
  'Quaternion', 'Plane', 'AABB', 'Projection', 'Color', 'RID', 'Callable', 'Signal',
  'Dictionary', 'Array', 'PackedByteArray', 'PackedInt32Array', 'PackedInt64Array',
  'PackedFloat32Array', 'PackedFloat64Array', 'PackedStringArray', 'PackedVector2Array',
  'PackedVector3Array', 'PackedColorArray', 'Variant',
]);

const TOKEN_RE =
  /(##[^\n]*)|(#[^\n]*)|("""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)|&?"(?:\\.|[^"\\\n])*"?|&?'(?:\\.|[^'\\\n])*'?)|(\$[A-Za-z_][\w/]*|%[A-Za-z_]\w*)|(@[A-Za-z_]\w*)|(\b(?:0x[0-9a-fA-F_]+|0b[01_]+|\d[\d_]*\.?[\d_]*(?:e[+-]?\d+)?)\b)|([A-Za-z_]\w*)(\s*\()?|([-+*/%=<>!&|^~:.,;()[\]{}]+)/g;

/** The script as colored spans. */
export function highlight(source: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let key = 0;
  const push = (text: string, color?: string) => {
    out.push(color ? <span key={key++} style={{ color }}>{text}</span> : text);
  };
  for (const match of source.matchAll(TOKEN_RE)) {
    const index = match.index ?? 0;
    if (index > last) push(source.slice(last, index));
    const [whole, doc, comment, string, nodePath, annotation, number, word, call, symbol] = match;
    const c = GODOT_COLORS;
    if (doc) push(doc, c.docComment);
    else if (comment) push(comment, c.comment);
    else if (string) push(string, c.string);
    else if (nodePath) push(nodePath, c.nodePath);
    else if (annotation) push(annotation, c.annotation);
    else if (number) push(number, c.number);
    else if (word) {
      const color = CONTROL_FLOW.has(word)
        ? c.controlFlow
        : KEYWORDS.has(word)
          ? c.keyword
          : BUILTIN_TYPES.has(word)
            ? c.type
            : call
              ? c.function
              : /^[A-Z]/.test(word) && !/^[A-Z0-9_]+$/.test(word)
                ? c.userType
                : undefined;
      push(word, color);
      if (call) push(call, c.symbol);
    } else if (symbol) push(symbol, c.symbol);
    else push(whole);
    last = index + whole.length;
  }
  if (last < source.length) push(source.slice(last));
  return out;
}
