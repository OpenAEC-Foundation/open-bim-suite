// The page of the web app as a workplace serves it: in a sandboxed frame without an origin of its
// own, with only the files beside it and no script in the page itself (docs/host.md).
import { origins } from "./bridge.js";

const SITE = /[ \t]*<!-- site -->[\s\S]*?<!-- \/site -->\r?\n?/g;
const INLINE = /<script\b(?![^>]*\ssrc=)([^>]*)>([\s\S]*?)<\/script>/g;

// `html` without what only the public site has (`<!-- site -->` parts) and with its scripts in
// files of their own. `hosts`: the sites that may be its environment from another address.
export function workplace(html, hosts = []) {
  const files = {};
  let page = html.replace(SITE, "").replace(INLINE, (_, about, text) => {
    const name = `start-${Object.keys(files).length + 1}.js`;
    files[name] = `${text.trim()}\n`;
    const module = /\btype=["']?module\b/.test(about) ? ' type="module"' : "";
    return `<script${module} src="./${name}"></script>`;
  });
  if (hosts.length) {
    const wrong = hosts.filter((one) => origins(one).length !== 1);
    if (wrong.length) throw new Error(`Not the origin of a site (https://name, without a path): ${wrong.join(", ")}`);
    // first of all, so that the app finds its environment when it starts
    page = page.replace(/<head>/, `<head>\n    <meta name="openaec-host-origins" content="${hosts.join(" ")}" />\n    <script type="module" src="./bridge.js"></script>`);
  }
  return { page, files };
}

// What stops `files` (a name and its text; null for one that is no text) from working in that frame.
export function problems(files) {
  const found = [];
  const page = files["index.html"];
  if (page === undefined) return ["there is no index.html"];
  if ([...page.matchAll(INLINE)].length) found.push("index.html: a script in the page itself");
  if (/\son[a-z]+=["']/.test(page.replace(/<script[\s\S]*?<\/script>/g, ""))) found.push("index.html: a script in an attribute");
  if (/<base\b/i.test(page)) found.push("index.html: a <base>");
  for (const [, kind, address] of page.matchAll(/\s(src|href)=["']?([^"'\s>]+)/g)) {
    // (a link the user reads is not loaded; in the page there is none)
    if (/^([a-z][a-z0-9+.-]*:|\/)/i.test(address)) found.push(`index.html: ${kind} ${address} is not relative`);
    else if (!((address.replace(/^\.\//, "").split(/[?#]/)[0]) in files)) found.push(`index.html: ${address} is missing`);
  }
  const never = [
    [/\bserviceWorker\b/, "a service worker"],
    [/\bwindow\.open\s*\(/, "window.open"],
    [/\b(localStorage|sessionStorage|indexedDB)\b/, "storage of the browser"],
    [/\bdocument\.cookie\b/, "cookies"],
    [/\bfrom\s*["'](https?:)?\/\//, "a script of another site"],
  ];
  for (const [name, text] of Object.entries(files)) {
    if (text === null || !/\.(html|m?js)$/.test(name)) continue;
    for (const [pattern, what] of never) if (pattern.test(text)) found.push(`${name}: ${what}`);
  }
  if ("sw.js" in files) found.push("sw.js: a service worker");
  return found;
}
