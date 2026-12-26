// MathJax with SVG output, loaded on first use. The one LaTeX renderer for notes and drawings.

type Render = (tex: string, display: boolean) => HTMLElement;

let loading: Promise<Render> | null = null;

async function load(): Promise<Render> {
  const [{ mathjax }, { TeX }, { SVG }, { browserAdaptor }, { RegisterHTMLHandler }] = await Promise.all([
    import("@mathjax/src/js/mathjax.js"),
    import("@mathjax/src/js/input/tex.js"),
    import("@mathjax/src/js/output/svg.js"),
    import("@mathjax/src/js/adaptors/browserAdaptor.js"),
    import("@mathjax/src/js/handlers/html.js"),
  ]);
  await Promise.all([
    import("@mathjax/src/js/input/tex/base/BaseConfiguration.js"),
    import("@mathjax/src/js/input/tex/ams/AmsConfiguration.js"),
    import("@mathjax/src/js/input/tex/newcommand/NewcommandConfiguration.js"),
    import("@mathjax/src/js/input/tex/noundefined/NoUndefinedConfiguration.js"),
  ]);
  const adaptor = browserAdaptor();
  RegisterHTMLHandler(adaptor);
  const doc = mathjax.document(document, {
    InputJax: new TeX({ packages: ["base", "ams", "newcommand", "noundefined"] }),
    OutputJax: new SVG({ fontCache: "local" }),
  });
  return (tex, display) => doc.convert(tex, { display }) as HTMLElement;
}

export function renderMath(tex: string, display: boolean): Promise<HTMLElement> {
  loading ??= load();
  return loading.then((render) => render(tex, display));
}

/** SVG markup for a formula, for drawings that embed LaTeX. */
export async function mathSvg(tex: string): Promise<string> {
  const el = await renderMath(tex, true);
  return el.querySelector("svg")?.outerHTML ?? "";
}
