import code from '@/public/screenshots/editor-code.json';
import overview from '@/public/screenshots/editor-overview.json';
import welcome from '@/public/screenshots/editor-welcome.json';

type Rect = { x: number; y: number; w: number; h: number };
type Shot = { width: number; height: number; marks: Record<string, Rect> };

/**
 * The screenshots with numbered marks: each comes with where its controls
 * are (docs/scripts/editor-screenshots.sh saves them next to the image), so a
 * new screenshot moves its marks too.
 */
const shots: Record<string, { image: string; shot: Shot }> = {
  welcome: { image: '/screenshots/editor-welcome.png', shot: welcome },
  overview: { image: '/screenshots/editor-overview.png', shot: overview },
  code: { image: '/screenshots/editor-code.png', shot: code },
};

export type Note = {
  /** The mark's name in the screenshot's JSON, or several drawn as one. */
  mark: string | string[];
  /** What is there, a few words. */
  label: string;
  /**
   * Where the number goes, always outside the mark so it hides nothing of
   * it: on its left, above it (`center`) or under it. `left` falls back to
   * above when the mark touches the screenshot's left edge.
   */
  at?: 'left' | 'center' | 'below';
};

/** A screenshot with numbered marks over it and their legend under it. */
export function AnnotatedShot({ name, alt, notes }: { name: string; alt: string; notes: Note[] }) {
  const { image, shot } = shots[name];
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  return (
    <figure className="not-prose my-6">
      <div className="relative overflow-hidden rounded-lg border shadow-sm">
        <a href={`${base}${image}`} title="Open the screenshot full size">
          {/* eslint-disable-next-line @next/next/no-img-element -- a static export: no image optimizer */}
          <img src={`${base}${image}`} alt={alt} width={shot.width} height={shot.height} className="block h-auto w-full" />
        </a>
        {notes.map((note, index) => {
          const rect = union(shot, note.mark);
          if (!rect) return null;
          const side = note.at === 'left' && rect.x < shot.width * 0.03 ? 'center' : (note.at ?? 'center');
          const x = side === 'left' ? rect.x : rect.x + rect.w / 2;
          const y = side === 'left' ? rect.y + rect.h / 2 : side === 'below' ? rect.y + rect.h : rect.y;
          // The badge's near edge 4px off the mark's ring.
          const transform =
            side === 'left'
              ? 'translate(calc(-100% - 6px), -50%)'
              : side === 'below'
                ? 'translate(-50%, 6px)'
                : 'translate(-50%, calc(-100% - 6px))';
          return (
            <span key={String(note.mark)}>
              <span
                aria-hidden
                className="pointer-events-none absolute rounded-md ring-2 ring-amber-400"
                style={{
                  left: `${(rect.x / shot.width) * 100}%`,
                  top: `${(rect.y / shot.height) * 100}%`,
                  width: `${(rect.w / shot.width) * 100}%`,
                  height: `${(rect.h / shot.height) * 100}%`,
                }}
              />
              <span
                aria-hidden
                className="pointer-events-none absolute flex size-6 items-center justify-center rounded-full bg-amber-400 text-xs font-bold text-black shadow ring-1 ring-black/40"
                style={{ left: `${(x / shot.width) * 100}%`, top: `${(y / shot.height) * 100}%`, transform }}
              >
                {index + 1}
              </span>
            </span>
          );
        })}
      </div>
      <figcaption className="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-sm text-fd-muted-foreground">
        {notes.map((note, index) => (
          <span key={String(note.mark)} className="flex items-center gap-1.5">
            <span className="flex size-5 items-center justify-center rounded-full bg-amber-400 text-xs font-bold text-black">
              {index + 1}
            </span>
            {note.label}
          </span>
        ))}
      </figcaption>
    </figure>
  );
}

/** The rectangle around the named marks. */
function union(shot: Shot, names: string | string[]): Rect | undefined {
  const rects = [names].flat().map((name) => shot.marks[name]);
  if (rects.length === 0 || rects.some((rect) => !rect)) return undefined;
  const x = Math.min(...rects.map((rect) => rect.x));
  const y = Math.min(...rects.map((rect) => rect.y));
  const right = Math.max(...rects.map((rect) => rect.x + rect.w));
  const bottom = Math.max(...rects.map((rect) => rect.y + rect.h));
  return { x, y, w: right - x, h: bottom - y };
}
