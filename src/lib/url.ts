// Which link targets are web addresses. A target with no scheme ("www.example.com", "example.com/a")
// must open the browser; everything else without a scheme is a note.

const WEB = /^(https?:|mailto:)/i;
const WWW = /^www\.[\w-]+(\.[\w-]+)*(:\d+)?([/?#]\S*)?$/i;
// Bare hosts count only under a well-known suffix, so `notes.md` or `a.b` stay note names.
const TLDS =
  "com|org|net|io|dev|app|ai|co|me|ch|de|fr|it|es|nl|eu|uk|us|info|edu|gov|xyz|wiki|sh|tv|ly|so|cloud|page|site|online";
const HOST = new RegExp(`^[\\w-]+(\\.[\\w-]+)*\\.(${TLDS})(:\\d+)?([/?#]\\S*)?$`, "i");

/** The URL to open for a web target, adding `https://` when it has no scheme; `null` for a note. */
export function webUrl(target: string): string | null {
  const t = target.trim();
  if (WEB.test(t)) return t;
  if (WWW.test(t) || HOST.test(t)) return `https://${t}`;
  return null;
}

/** `decodeURI` that keeps a target it cannot decode ("100% sure") instead of throwing. */
export function decodeTarget(target: string): string {
  try {
    return decodeURI(target);
  } catch {
    return target;
  }
}
