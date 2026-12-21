// Usage: node scripts/modeller-studios/build.mjs <directory containing the executable>
// Set OPEN_FRAME_STUDIO_REPO or OPEN_STAIR_STUDIO_REPO to use other checkouts.
// Prepare the matching web kernel with npm run build:wasm in the frame UI first.
import { readFileSync, mkdirSync, copyFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
if (!process.argv[2]) throw Error('Expected the Modeller output directory');
if (process.platform !== 'win32') throw Error('The linked Studio host requires Windows');
const bin = resolve(process.argv[2]);
const out = join(bin, 'studios');
const github = join(homedir(), 'Documents', 'GitHub');
const frame = join(process.env.OPEN_FRAME_STUDIO_REPO || join(github,'Open-Frame-Studio'), 'ui');
const stair = process.env.OPEN_STAIR_STUDIO_REPO || join(github, 'open-stair-studio');
const wasm = process.env.OPEN_FRAME_STUDIO_WASM || join(frame, 'public','wasm');
const version = root => JSON.parse(readFileSync(join(root,'package.json'),'utf8')).version;
if (version(wasm) !== version(frame)) throw Error('Frame UI and web kernel versions differ');
for (const [name, root] of [['frame',frame], ['stair',stair]]) {
  const local = createRequire(join(root,'package.json'));
  const { build } = await import(pathToFileURL(local.resolve('vite')));
  const outDir = join(out,name);
  const hook = readFileSync(new URL(name+'.js', import.meta.url),'utf8');
  const extra = file => readFileSync(new URL(file,import.meta.url),'utf8');
  const bar = extra('parts.js')+'\n'+extra('bar.js');
  const context = extra('context.js');
  let applied = false;
  await build({
    root, base:'./', configFile:join(root,'vite.config.js'),
    build:{outDir, emptyOutDir:false, target:'es2022'},
    plugins:[{name:'modeller-studio',enforce:'pre',load(id) {
      if (name==='stair' && id.replaceAll('\\','/').endsWith('/src/StairViewport.svelte')) {
        const code = readFileSync(id,'utf8');
        if(!code.includes('buildViewportMesh(geometry, system)')) throw Error('Unknown stair viewport');
        return code.replace('<script>',()=>'<script>\n'+context+'\n')
          .replace('buildViewportMesh(geometry, system)','buildViewportMesh(withContext(geometry,contextVisible), system)');
      }
      if (!id.replaceAll('\\','/').endsWith('/src/App.svelte')) return;
      const code=readFileSync(id,'utf8');
      if (!code.includes('<script>')) throw Error('Unexpected editor entry');
      applied = true;
      return code.replace('<script>',()=>'<script>\n'+hook+'\n'+bar+'\n');
    }}],
  });
  if (!applied) throw Error('Editor integration was not applied');
  if (name==='frame') {
    mkdirSync(join(outDir,'wasm'), {recursive:true});
    for (const file of ['ofs_wasm.js','ofs_wasm_bg.wasm','package.json'])
      copyFileSync(join(wasm,file),join(outDir,'wasm',file));
  }
}

// Build the standalone host independently of the Modeller's Cargo workspace.
const manifest = fileURLToPath(new URL('../../crates/studio-link/Cargo.toml', import.meta.url));
const args = ['--locked', '--manifest-path', manifest];
const output = execFileSync('cargo', ['build', ...args, '--message-format=json-render-diagnostics'], {
  encoding:'utf8', stdio:['ignore','pipe','inherit'], maxBuffer:32*1024*1024
});
const host = output.trim().split('\n').map(line=>JSON.parse(line))
  .find(item=>item.target?.name === 'studio-link' && item.executable);
if (!host) throw Error('Missing Studio host executable');
for (const name of ['frame','stair'])
  copyFileSync(host.executable, join(bin,'open-'+name+'-studio.exe'));
copyFileSync(process.env.WEBVIEW2_LOADER || join(stair,'src-tauri','WebView2Loader.dll'),
  join(bin,'WebView2Loader.dll'));
