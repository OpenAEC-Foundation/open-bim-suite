let contextVisible=window.showStudioContext!==false;
onMount(()=>{
  const toggle=()=>contextVisible=window.showStudioContext;
  window.addEventListener('studio-context',toggle);
  return ()=>window.removeEventListener('studio-context',toggle);
});
function withContext(source,visible) {
  if(!visible || !window.studioContext?.length) return source;
  const [x,y,z,c,s]=window.studioAnchor??[0,0,0,1,0];
  const faces=window.studioContext.map(t=>[0,3,6].map(i=>({
    x:1000*(x+c*t[i]-s*t[i+1]),y:1000*(y+s*t[i]+c*t[i+1]),z:1000*(z+t[i+2])
  })));
  return {...source,componentParts:[...(source.componentParts??[]),{faces,material:'context'}]};
}
