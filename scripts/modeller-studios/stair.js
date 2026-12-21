import { buildViewportMesh as evaluateStair } from './viewport-mesh.js';
import { elevationOf as studioElevation } from './stairwell.js';

function currentDesign() {
  const item=activeView==='Trapontwerp' && wellItem;
  if (!item && (!model.stairEnabled || invalidGeometry))
    throw Error('Select a valid stair first.');
  const selection=item ? item.id : null;
  const source=item ? {componentParts:assemblies.find(a=>a.instance.id===selection)?.parts}
    : {...geometry, housings:workshop.housings, riserJoinery:workshop.riserJoinery,
       finishedTimber:workshop.finishedTimber, treads:timberSystem?workshop.treads:geometry.treads,
       componentParts:[...details,...(timberSystem?[...(geometry.landingFrame??[]),...(geometry.landingFasteners??[])]:[])]};
  const mesh=evaluateStair(source,model.engineering.structureType);
  const origin=studioOrigin(geometry, item, well);
  const [ox,oy,oz,c,s]=origin;
  const v=new Float32Array(mesh.bytes.buffer);
  const vertex=i=>{
    const x=v[i*8]-ox, y=v[i*8+1]-oy;
    return [c*x+s*y,c*y-s*x,v[i*8+2]-oz];
  };
  const parts=[];
  for(const {start,end,color} of mesh.parts) {
    const part=studioPart(color[3]<255);
    for(let i=start;i<end;i+=3) {
      const a=vertex(i),b=vertex(i+1),d=vertex(i+2);
      const u=b.map((x,j)=>x-a[j]), w=d.map((x,j)=>x-a[j]);
      const n=[c*v[i*8+3]+s*v[i*8+4],c*v[i*8+4]-s*v[i*8+3],v[i*8+5]];
      const dot=(u[1]*w[2]-u[2]*w[1])*n[0]+(u[2]*w[0]-u[0]*w[2])*n[1]+(u[0]*w[1]-u[1]*w[0])*n[2];
      if(dot<0) part.add(a,d,b); else part.add(a,b,d);
    }
    part.finish(parts);
  }
  if(!parts.length) throw Error('The stair has no geometry.');
  return {project:{...model,designSelection:selection},parts};
}

function studioOrigin(geo,item,well) {
  if(item) {
    const t=item.rotation*Math.PI/180;
    return [item.x/1000,item.y/1000,studioElevation(well,item.storey)/1000,Math.cos(t),Math.sin(t)];
  }
  const first=geo?.treads?.[0], axis=first?.direction??{x:1,y:0};
  const a=geo?.flights?.[0]?.origin??first?.center??{x:0,y:0};
  return [a.x/1000,a.y/1000,0,axis.x,axis.y];
}
$: window.studioAnchor=studioOrigin(geometry,activeView==='Trapontwerp' && wellItem,well);

async function loadDesign(data) {
  const next = readProject({stairEnabled:true,...data.project});
  showSession(startSession(next));
  activeView = '3D-model';
  activeRibbon = 'Trap ontwerpen';
  restoreDesign(next);
  await tick();
}
