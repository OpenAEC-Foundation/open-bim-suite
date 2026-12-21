if (window.modellerSelection?.context) {
  window.studioContext=window.modellerSelection.context;
  window.modellerSelection=window.modellerSelection.selection;
}
// Runs in the editor component so commands use its current design and its own file parser.
onMount(() => {
  const bar = document.createElement('div');
  bar.style.cssText = 'display:flex;align-items:center;gap:8px;position:fixed;bottom:0;left:0;right:0;z-index:10000;background:#f5f6f7;border-top:1px solid #ccc;padding:4px 12px;color:#242632;font:13px system-ui';
  const label = document.createElement('strong');
  label.textContent = 'BIM Modeller';
  label.style.marginRight = 'auto';
  bar.append(label);
  const busy = value => bar.querySelectorAll('button').forEach(b=>b.disabled=value);
  let pending = false;
  const send = (action, data={}) => {
    window.ipc.postMessage(JSON.stringify({action,...data}));
    pending = action !== 'ready';
  };
  window.modellerReply = message => {
    pending = false;
    busy(false);
    window.alert(message);
  };
  const button = (name,run) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = name;
    b.style.cssText = 'border:1px solid #aaa;border-radius:4px;background:white;color:#242632;font:13px system-ui;padding:4px 10px;cursor:pointer';
    b.onclick = async () => {
      busy(true);
      try { await run(); } catch(error) { window.alert(error.message); }
      finally { if (!pending) busy(false); }
    };
    bar.append(b);
  };
  button('Cancel',()=>send('close'));
  if (window.studioContext?.length) {
    const show = document.createElement('label');
    const toggle=document.createElement('input');
    toggle.type='checkbox';
    toggle.checked=true;
    toggle.onchange=()=>{
      window.showStudioContext=toggle.checked;
      window.dispatchEvent(new Event('studio-context'));
    };
    show.append(toggle,' Project context');
    bar.append(show);
  }
  button('Place in model',async()=>send('place',await currentDesign()));
  const primary = () => bar.lastChild.style.background = '#ffe4c7';
  primary();
  busy(true);
  document.body.append(bar);
  const css = document.createElement('style');
  css.textContent='#app {height:calc(100vh - 40px)!important}';
  document.head.append(css);
  setTimeout(async()=>{
    try {
      if (window.modellerSelection) {
        await loadDesign(window.modellerSelection);
        bar.lastChild.style.background = 'white';
        button('Update selected',async()=>send('update',await currentDesign()));
        primary();
      }
      send('ready');
    } catch(error) {
      window.alert('Could not open the selected design. ' + error.message);
    } finally { busy(false); }
  },0);
  return () => { bar.remove(); css.remove(); delete window.modellerReply; };
});
