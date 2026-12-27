const paths={
  down:"M6 9l6 6 6-6",up:"M6 15l6-6 6 6",plus:"M5 12h14M12 5v14",minus:"M5 12h14",
  play:"M6 4l13 8-13 8z",pause:"M6 5h3v14H6zM15 5h3v14h-3z",stop:"M5.5 5.5h13v13h-13z",
  back:"M5 5v14M19 5L8 12l11 7z",loop:"M17 2l4 4-4 4M21 6H7a4 4 0 0 0-4 4v2m4 10l-4-4 4-4m-4 4h14a4 4 0 0 0 4-4v-2",
  open:"M3 19V5h7l2 3h8v3M3 19l3-8h16l-3 8z",save:"M4 3h12l5 5v13H3V3zM7 3v6h9V3M7 21v-8h10v8",
  edit:"M4 16L16 4a2.8 2.8 0 0 1 4 4L8 20l-5 1zM14 6l4 4",disc:"M22 12A10 10 0 1 1 2 12a10 10 0 0 1 20 0M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0",
  undo:"M8 5L3 10l5 5M3 10h11a6 6 0 0 1 6 6v2",redo:"M16 5l5 5-5 5m5-5H10a6 6 0 0 0-6 6v2",
  download:"M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",copy:"M8 8h12v13H8zM4 16H3V3h12v1",
  wave:"M2 13h3l3-9 5 16 3-12 2 5h4",volume:"M3 9h4l5-4v14l-5-4H3zM16 8q4 4 0 8M19 5q7 7 0 14",
  terrain:"M2 15C0 8 10 2 15 3s9 9 6 14S5 23 2 15zM6 14c-2-4 5-8 8-7s6 7 3 9-10 3-11-2zM10 13q2-4 4 0t-4 0",
  dice:"M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2M7 7h.9M16 7h.9M7 17h.9M16 17h.9M11.5 12h1",
  dots:"M4 12h1m6.5 0h1m6.5 0h1", trash:"M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7",
  grid:"M3 4h5v5H3zM12 4h9v5h-9zM3 14h9v5H3zM16 14h5v5h-5z",
  piano:"M3 4h18v16H3zM8 4v9m0 3v4m8-16v9m0 3v4M6.7 5h2.6v7H6.7zM15 5h2v7h-2z",
  beats:"M3 4h7v7H3zM14 4h7v7h-7zM3 15h7v5H3zM14 15h7v5h-7z",
  bass:"M2 12q5-16 10 0t10 0M2 17q5-16 10 0t10 0",pad:"M2 8q5-6 10 0t10 0M2 13q5-6 10 0t10 0M2 18q5-6 10 0t10 0",
  hats:"M2 9h20M5 13h14M12 5v4m0 4v7m-4 1 4-4 4 4",snare:"M3 10h18v9H3zM3 10l6 9 6-9 6 9M6 3l6 4 6-4",
  bell:"M5 16c4-3 0-12 7-12s3 9 7 12H5M10 20h4",
};
function svg(name,size=17) {
  const fill=["play","stop","pause","back"].includes(name)?"currentColor":"none";
  return '<svg width="'+size+'" height="'+size+'" viewBox="0 0 24 24" fill="'+fill+'" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="'+(name==="dots"?3.3:1.75)+'" aria-hidden="true"><path d="'+paths[name]+'"/></svg>';
}
function icon(el,name,title) {
  el.innerHTML=svg(name);
  el.title=title; el.setAttribute("aria-label",title);
}
document.querySelectorAll("[data-icon]").forEach(el=>{
  el.insertAdjacentHTML("afterbegin",svg(el.dataset.icon));
  if(el.title) el.setAttribute("aria-label",el.title);
});
document.querySelectorAll("[data-end]").forEach(el=>el.insertAdjacentHTML("beforeend",svg(el.dataset.end,14)));

const colors=["#70e7c1","#b49bff","#ff996e","#f47f9d","#f4cb66","#76beff","#f0a2fd","#aeda71"];
const symbols=["pad","wave","bell","bass","piano","wave","disc","snare","hats"];
const scales={"C minor":[0,2,3,5,7,8,10,12],"C major":[0,2,4,5,7,9,11,12],
  "Chromatic":[0,1,2,3,4,5,6,7,8,9,10,11]};
const keys=["C","C♯","D","D♯","E","F","F♯","G","G♯","A","A♯","B"];
const label=k=>keys[k%12]+(Math.floor(k/12)-1);
const pitchFor=t=>(t.octave+1)*12;
const pitches=t=>scales[t.scale].map(k=>k+pitchFor(t)).reverse();
const current=()=>project.tracks.find(t=>t.id===project.sel);
const slot="opendaw.studio.v1";
let project, page=0, previous=[], future=[], stored=true, toastTimer;
function track(id,name,i=4,octave=4) {
  const [x,y]=centers[i];
  return {id,name,x,y,octave,mode:i>5?"beats":"pattern",scale:"C minor",volume:78,
    mute:false,solo:false,pan:0,tone:50,decay:50,notes:[]};
}
function fresh(demo=false) {
  if(demo) return parse(new TextDecoder().decode(Uint8Array.from(atob(example),c=>c.charCodeAt(0))));
  return {name:"Untitled",bpm:112,bars:1,master:82,sel:0,tracks:[track(0,"Track 1")]};
}
function notify(text) {
  $("message").hidden=false; $("message").textContent=text;
  clearTimeout(toastTimer); toastTimer=setTimeout(()=>$("message").hidden=true,2600);
}
function persist() {
  try { localStorage.setItem(slot,JSON.stringify(project)) }
  catch { if(stored) notify("Autosave unavailable. Use Save project to keep edits."); stored=false }
}
const snapshot=()=>JSON.stringify(project);
function commit(before) {
  if(before===snapshot()) return;
  previous.push(before);
  if(previous.length>80) previous.shift();
  future=[]; historyButtons(); persist();
}
function mutate(fn) { const before=snapshot(); fn(); commit(before); paint() }
function historyButtons() {
  $("undo").disabled=!previous.length;
  $("redo").disabled=!future.length;
}
function restore(src,dst) {
  if(!src.length) return;
  dst.push(snapshot()); const resume=playing;
  pause(false); project=JSON.parse(src.pop());
  step=Math.min(step,project.bars*16-1); page=Math.floor(step/16);
  paint(); persist(); if(resume) play();
}
function check(ok) { if(!ok) throw Error("Invalid project or unsupported score") }
const int=(n,a,b)=>Number.isInteger(n)&&n>=a&&n<=b;
function validate(p) {
  check(typeof p.name==="string" && p.name.length<=80 && int(p.bars,1,4) &&
    int(p.bpm,40,240) && int(p.master,0,100) && Array.isArray(p.tracks) && int(p.tracks.length,1,32));
  const ids=new Set();
  for(const t of p.tracks) {
    check(int(t.id,0,31) && !ids.has(t.id) && typeof t.name==="string" && t.name.length<=80);
    ids.add(t.id);
    check(int(t.x,0,1000)&&int(t.y,0,1000)&&int(t.volume,0,100)&&int(t.pan,-100,100)&&int(t.tone,0,100)
      && int(t.decay,0,100) && int(t.octave,0,7) && Object.hasOwn(scales,t.scale)
      && ["pattern","beats"].includes(t.mode) && Array.isArray(t.notes));
    const ends={};
    for(const [s,len,k,v] of t.notes.slice().sort((a,b)=>a[0]-b[0])) {
      check(int(s,0,p.bars*16-1)&&int(len,1,16-s%16)&&int(k,12,108)&&int(v,1,127)&&(ends[k]??0)<=s);
      ends[k]=s+len;
    }
  }
  check(ids.has(p.sel) && p.tracks.reduce((n,t)=>n+t.notes.length,0)<=8192);
  return p;
}
function serialize() {
  const meta={name:project.name,master:project.master,sel:project.sel,
    tracks:project.tracks.map(({name,id,mode,octave,scale,volume,mute,solo})=>({id,name,mode,octave,scale,volume,mute,solo}))};
  let text="OD1 960\n# studio "+JSON.stringify(meta)+"\ntempo 0 "+tempo()+"\n";
  for(const t of project.tracks) {
    text+="sound "+[t.id,t.x,t.y,level(t),t.pan,t.tone,t.decay].join(" ")+"\n";
    for(const [s,n,k,v] of t.notes) text+=[240*s,240*n,t.id,0,k,v].join(" ")+"\n";
  }
  return text+"end "+3840*project.bars+"\n";
}
function parse(text) {
  const p={tracks:[],bpm:120,bars:1,master:100,name:"Imported",sel:0};
  let meta, end=0, tempoSeen=false, header=false;
  function get(id) {
    let a=p.tracks.find(t=>t.id===id);
    if(!a) {a=track(id,"Track "+(id+1)); p.tracks.push(a)}
    return a;
  }
  for(let line of text.split(/\r?\n/)) {
    if(line.startsWith("# studio ")) {meta=JSON.parse(line.slice(9));continue}
    line=line.split("#")[0].trim();
    if(!line) continue;
    if(!header) {check(line==="OD1 960");header=true;continue}
    const parts=line.split(/\s+/), [op,...f]=parts;
    if(op==="sound") {
      const [id,x,y,volume,pan,tone,decay]=f.map(Number);
      check(f.length===7&&int(volume,0,100));
      Object.assign(get(id),{x,y,volume,pan,tone,decay});
    } else if(op==="tempo") {
      check(!tempoSeen&&f.length===2&&f[0]==="0"); tempoSeen=true;
      p.bpm=Math.round(60000000/Number(f[1]));
    } else if(op==="end") {
      check(f.length===1); end=Math.max(end,Number(f[0]));
    } else {
      const [s,n,id,ch,k,v]=parts.map(Number);
      check(parts.length===6&&ch===0);
      get(id).notes.push([s/240,n/240,k,v]); end=Math.max(end,s+n);
    }
  }
  check(header);p.bars=Math.max(1,Math.ceil(end/3840));p.sel=p.tracks[0]?.id;
  if(meta) {
    p.name=meta.name;p.master=meta.master;p.sel=meta.sel;
    for(const t of p.tracks) {
      const {name,mode,octave,scale,volume,mute,solo}=meta.tracks.find(m=>m.id===t.id);
      Object.assign(t,{name,mode,octave,scale,volume,mute,solo});
    }
  } else {
    for(const t of p.tracks) if(t.notes.length) {
      t.octave=clamp(Math.floor(t.notes[0][2]/12)-1,0,7);
      if(t.notes.some(n=>!pitches(t).includes(n[2]))) t.scale="Chromatic";
    }
  }
  return validate(p);
}
function download(name,content,type) {
  const a=document.createElement("a");
  const url=URL.createObjectURL(new Blob([content],{type}));
  a.href=url; a.download=name; a.click();
  setTimeout(()=>URL.revokeObjectURL(url),30000);
}
function save() {download(project.name+".od",serialize(),"text/plain");notify("Saved "+project.name+".od")}
function replace(song) {
  pause(); const before=snapshot();
  project=song;commit(before);paint();persist();
}
function ask(title,value,yes,done) {
  const dialog=$("ask"), input=$("answer");
  $("question").textContent=title; $("confirm").textContent=yes;
  input.hidden=value===null; input.value=value??""; input.required=!input.hidden;
  dialog.returnValue="";
  dialog.onclose=()=>{if(dialog.returnValue==="ok" && (input.hidden||input.value.trim())) done(input.value.trim())};
  dialog.showModal(); if(!input.hidden) {input.focus();input.select()}
}
$("cancel").onclick=()=>$("ask").close("cancel");
function popup(btn,id) {
  $(btn).onclick=()=>{
    const show=$(id).hidden;
    closePops(); $(id).hidden=!show;
  };
}
function closePops(){document.querySelectorAll(".popup").forEach(el=>el.hidden=true)}
document.addEventListener("click",e=>{ if(!e.target.closest(".pop>button")) closePops() });
popup("project","files");popup("export","exports");popup("trackMenu","trackOptions");
$("open").onclick=()=>$("file").click();
$("file").onchange=async e=>{
  const f=e.target.files[0]; if(!f) return;
  try { check(f.size<=384*1024); replace(parse(await f.text()));notify("Opened "+project.name) }
  catch {notify("Could not open this file. Choose a studio OD1 project.")}
  e.target.value="";
};
$("score").onclick=$("save").onclick=save;
$("wav").onclick=async()=>{ $("wav").disabled=true; try {await bounce()} finally {$("wav").disabled=false} };
$("rename").onclick=()=>ask("Project name",project.name,"Rename",v=>mutate(()=>project.name=v));
$("new").onclick=()=>ask("New project","Untitled","Create",v=>replace({...fresh(),name:v}));
$("demo").onclick=()=>ask("Load the demo in place of this project?",null,"Load demo",()=>replace(fresh(true)));
$("undo").onclick=()=>restore(previous,future);
$("redo").onclick=()=>restore(future,previous);
$("play").onclick=play; $("back").onclick=()=>seek(0); $("stop").onclick=()=>pause();
$("loop").onclick=()=>{looping=!looping;$("loop").setAttribute("aria-pressed",looping)};
function bpm(v) { mutate(()=>project.bpm=clamp(Math.round(v)||project.bpm,40,240)) }
$("bpm").onchange=e=>bpm(+e.target.value);
$("faster").onclick=()=>bpm(project.bpm+1); $("slower").onclick=()=>bpm(project.bpm-1);

function fit(el) {
  const scale=Math.min(2,devicePixelRatio||1);
  const w=Math.round(el.clientWidth*scale),h=Math.round(el.clientHeight*scale);
  if(w!==el.width||h!==el.height){el.width=w;el.height=h}
  const g=el.getContext("2d");
  g.setTransform(scale,0,0,scale,0,0);
  return [g,el.clientWidth,el.clientHeight];
}

// Draw a continuous topographic projection. Color follows the same mixture
// as the synth. Ripples and grain affect the drawing only.
const inks=[[92,85,221],[77,135,248],[234,107,176],[24,152,184],[47,213,171],[153,102,248],
  [69,86,182],[218,95,144],[249,146,71]];
function terrain() {
  const el=$("land"),[g,w,h]=fit(el);
  if(!w||!h) return;
  const W=el.width,H=el.height, pixels=g.createImageData(W,H), data=pixels.data;
  const cols=Math.ceil(w/6)+1,rows=Math.ceil(h/6)+1, field=[];
  for(let j=0;j<rows;j++) for(let i=0;i<cols;i++) {
    const m=weights(i*1000/(cols-1),j*1000/(rows-1)), rgb=[0,0,0];
    for(let n=0;n<9;n++) for(let k=0;k<3;k++) rgb[k]+=inks[n][k]*m[n];
    field.push(rgb);
  }
  const heights=new Float32Array(W*H);
  const {sin,cos,sqrt,abs}=Math;
  for(let j=0;j<H;j++) for(let i=0;i<W;i++) {
    const x=i/W,y=j/H;
    const u=x+.044*sin(y*9+x*4)+.018*sin(x*15-y*12)+.009*cos(27*y+21*x);
    const v=y+.08*cos(x*8-y*4)+.035*cos(x*20+y*10)+.017*sin(y*21-x*29);
    heights[j*W+i]=.43*sin(u*11+v*3)+.33*cos(v*9-u*5)+.15*sin(u*17-v*8)+
      .09*cos(u*27+v*13)+.15*sin(9*x+6*y)+.12*sin(7*x-8*y);
  }
  let seed=94;
  for(let j=0;j<H;j++) for(let i=0;i<W;i++) {
    const x=i/W,y=j/H,k=j*W+i,z=heights[k],a=x*(cols-1),b=y*(rows-1);
    const n=(b|0)*cols+(a|0),fx=a%1,fy=b%1;
    const grad=sqrt((z-heights[i?k-1:k])**2+(z-heights[j?k-W:k])**2);
    const level=z*8.5,line=abs(level-Math.round(level))/(grad*8.5+.00001);
    const light=clamp(1.15-line*w/W,0,1)*(Math.round(level)%4? .34:.68);
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    const grain=(seed/4294967296-.5)*13;
    const intensity=.44+z*.18+.17*cos(3*y-1.6)+.10*sin(x*10-y*3);
    for(let c=0;c<3;c++) {
      const color=(field[n][c]*(1-fx)+field[n+1][c]*fx)*(1-fy)
        +(field[n+cols][c]*(1-fx)+field[n+cols+1][c]*fx)*fy;
      data[4*k+c]=[6,9,22][c]+color*intensity+light*(78+color*.46)+grain;
    }
    data[4*k+3]=255;
  }
  g.putImageData(pixels,0,0);
  g.fillStyle="#ffffff50";
  for(let x=15;x<w;x+=22) for(let y=15;y<h;y+=22) g.fillRect(x,y,1,1);
  g.fillStyle="#ffffff80";
  for(let x=15;x<w;x+=110) for(let y=15;y<h;y+=110) {g.fillRect(x-2,y,5,1); g.fillRect(x,y-2,1,5)}
}
function scope() {
  const t=current(),[g,w,h]=fit($("wave"));
  g.clearRect(0,0,w,h);
  g.fillStyle="#ffffff1a";
  for(let x=6;x<w;x+=10) for(let y=6;y<h;y+=10)g.fillRect(x,y,1,1);
  g.fillRect(0,h/2,w,.6);
  const wave=new Float32Array(2048);
  samples(argsFor(t,region(t)>5?36:48,115,12000,100),2048,data=>{
    for(let i=0;i<wave.length;i++)wave[i]=data[i*2]+data[i*2+1];
  });
  const peak=Math.max(.01,...wave.map(Math.abs));
  g.strokeStyle=colors[t.id%8]; g.lineWidth=1.55;
  g.shadowBlur=7; g.shadowColor=g.strokeStyle+"88";
  g.beginPath();
  for(let x=0;x<=w*2;x++) {
    const i=Math.round(x/(2*w)*2047);
    g.lineTo(x/2,h*(.5-.34*wave[i]/peak));
  }
  g.stroke();g.shadowBlur=0;
}
let meterPeak=0;
function meter(peak) {
  const [g,w,h]=fit($("meter"));
  if(!w) return;
  meterPeak=Math.max(peak,meterPeak*.91);
  const db=20*Math.log10(meterPeak||.0001);
  for(let i=0;i<42;i++) {
    const on=i<42*(1+db/54);
    g.fillStyle=on?(i<33?"#73eec2":i<39?"#edcb67":"#ff8b7c"):"#333640";
    g.fillRect(i*w/42,0,w/42-1.4,h);
  }
}
const map=$("map");
function mapState() {
  const t=current(),i=region(t);
  $("cursor").style.left=t.x/10+"%"; $("cursor").style.top=t.y/10+"%";
  $("coords").textContent="X "+(t.x/1000).toFixed(2)+"   Y "+(t.y/1000).toFixed(2);
  for(const [n,el] of [...$("regions").children].entries()) {
    el.classList.toggle("near",n===i);
    const [x,y]=centers[n];
    el.classList.toggle("close",Math.abs(x-t.x)*map.clientWidth<44000&&Math.abs(y-t.y)*map.clientHeight<24000);
  }
  const symbol=document.querySelector(".active .symbol");
  if(symbol)symbol.innerHTML=svg(symbols[i]);
  scope();
}
function move(x,y,hear=true) {
  const t=current();
  t.x=clamp(Math.round(x),0,1000); t.y=clamp(Math.round(y),0,1000);
  mapState(); if(hear) audition(undefined,106,!!exploring);
}
centers.forEach(([x,y],i)=>{
  const el=document.createElement("button");el.className="region";el.textContent=names[i];
  el.style.left=x/10+"%";el.style.top=y/10+"%";el.title="Play "+names[i];
  el.onclick=e=>{
    if(e.detail===0) {const before=snapshot();move(x,y);commit(before)}
  };
  $("regions").append(el);
});
let exploring, lastPreview=0;
function locate(e,hear) {
  const r=map.getBoundingClientRect();
  move((e.clientX-r.left)*1000/r.width,(e.clientY-r.top)*1000/r.height,hear);
}
map.onpointerdown=e=>{
  if(e.button!==0 || exploring) return;
  exploring=snapshot(); map.setPointerCapture(e.pointerId);
  const i=[...$("regions").children].indexOf(e.target.closest(".region"));
  if(i>=0)move(...centers[i]);else locate(e,true);
  lastPreview=performance.now();
};
map.onpointermove=e=>{
  if(!exploring||!map.hasPointerCapture(e.pointerId))return;
  const now=performance.now(), hear=now-lastPreview>85;
  locate(e,hear); if(hear)lastPreview=now;
};
map.onlostpointercapture=()=>{
  if(exploring) {
    if(previewSource && (previewSource.x!==current().x||previewSource.y!==current().y)) {
      audition(undefined,106,true);
    }
    commit(exploring);exploring=null;
  }
};
map.onkeydown=e=>{
  const dir={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
  if(!dir)return;
  e.preventDefault();const before=snapshot(),n=e.shiftKey?1:14,t=current();
  move(t.x+n*dir[0],t.y+n*dir[1]);commit(before);
};
$("random").onclick=()=>{const before=snapshot();move(Math.random()*1000,Math.random()*1000);commit(before)};
$("preview").onclick=()=>audition();
function fillRange(el) {
  el.style.setProperty("--v",100*(el.value-(+el.min))/(el.max-el.min)+"%");
}
function slider(el,target,key,update) {
  el.value=target[key];fillRange(el);
  let before;
  el.oninput=()=>{
    before??=snapshot();target[key]=+el.value;fillRange(el);update();
  };
  el.onchange=()=>{if(before)commit(before);before=null};
}
function controls() {
  const t=current();
  $("trackTitle").textContent=t.name;
  $("params").replaceChildren();
  for(const key of ["tone","decay","pan"]) {
    const wrap=document.createElement("label");wrap.className="param";
    wrap.innerHTML='<div class="line">'+key[0].toUpperCase()+key.slice(1)+'<output></output></div><input type="range" aria-label="'+key+'" min="'+(key==="pan"?-100:0)+'" max="100">';
    $("params").append(wrap);
    const update=()=>{
      const n=t[key];
      wrap.querySelector("output").textContent=key==="pan"?(n===0?"Center":(n<0?"L ":"R ")+Math.abs(n)):n+"%";
    };
    const el=wrap.querySelector("input");
    slider(el,t,key,()=>{update();scope()}); update();
    el.ondblclick=()=>mutate(()=>t[key]=key==="pan"?0:50);
    el.onpointerup=()=>{if(!playing)audition()};
  }
}
function trackList() {
  $("count").textContent=project.tracks.length;
  $("tracks").replaceChildren();
  for(const t of project.tracks) {
    const el=document.createElement("div");
    el.className="track"+(t===current()?" active":"")+(audible(t)?"":" off");
    el.style.setProperty("--c",colors[t.id%8]); el.tabIndex=0; el.setAttribute("role","group");
    el.innerHTML='<div class="symbol">'+svg(symbols[region(t)])+'</div><div class="line"><span class="name"></span><button class="switch mute">M</button><button class="switch solo">S</button></div><input type="range" min="0" max="100">';
    el.querySelector(".name").textContent=t.name;
    const vol=el.querySelector("input"); vol.setAttribute("aria-label",t.name+" volume");
    slider(vol,t,"volume",()=>{levels();vol.title=t.volume+"%"});vol.title=t.volume+"%";
    for(const key of ["mute","solo"]) {
      const btn=el.querySelector("."+key);btn.title=(key==="mute"?"Mute ":"Solo ")+t.name;
      btn.setAttribute("aria-label",btn.title);btn.setAttribute("aria-pressed",t[key]);
      btn.onclick=e=>{e.stopPropagation();mutate(()=>t[key]=!t[key])};
    }
    el.onclick=e=>{if(!e.target.closest("input,button")) {project.sel=t.id;paint();persist()}};
    el.onkeydown=e=>{if(e.key==="Enter"&&e.target===el)el.click()};
    $("tracks").append(el);
  }
  const masterValue=()=>$("masterValue").textContent=project.master+"%";
  slider($("volume"),project,"master",()=>{masterValue();levels()});masterValue();
}
function addTrack(copy=false) {
  if(project.tracks.length>=32)return notify("All 32 track slots are in use");
  let id=0;while(project.tracks.some(t=>t.id===id))id++;
  const t=copy?{...structuredClone(current()),id,name:current().name.slice(0,33)+" copy"}:track(id,"Track "+(id+1));
  if(project.tracks.reduce((n,t)=>n+t.notes.length,0)+t.notes.length>8192)return notify("Note limit reached");
  mutate(()=>{project.tracks.push(t);project.sel=id});
  document.querySelector(".track.active").scrollIntoView({block:"nearest",inline:"nearest"});
  if(!copy) {map.focus({preventScroll:true});notify("Drag across the manifold to choose a sound")}
}
$("add").onclick=$("addTop").onclick=()=>addTrack();
$("duplicate").onclick=()=>addTrack(true);
$("trackRename").onclick=()=>ask("Track name",current().name,"Rename",v=>mutate(()=>current().name=v));
$("reset").onclick=()=>mutate(()=>Object.assign(current(),{tone:50,decay:50,pan:0}));
$("remove").onclick=()=>ask("Delete "+current().name+"?",null,"Delete",()=>{
  mutate(()=>{
    project.tracks.splice(project.tracks.indexOf(current()),1);
    if(!project.tracks.length)project.tracks.push(track(0,"Track 1"));
    project.sel=project.tracks[0].id;
  });
});

const grid=$("grid");
const two=n=>String(n).padStart(2,"0");
function position() {
  $("position").textContent=[Math.floor(step/16)+1,Math.floor(step%16/4)+1,step%4+1].map(two).join(".");
  grid.querySelectorAll(".playing").forEach(el=>el.classList.remove("playing"));
  if(playing) grid.querySelectorAll('[data-step="'+step+'"]').forEach(el=>el.classList.add("playing"));
}
function cell(text,cls,s,title) {
  const el=document.createElement("button");
  el.className=cls;el.textContent=text;
  if(s!=null)el.dataset.step=s;
  el.setAttribute("aria-label",title);
  grid.append(el);return el;
}
function editor() {
  const t=current(), beats=t.mode==="beats", pitch=pitches(t);
  $("pattern").setAttribute("aria-pressed",!beats);$("beats").setAttribute("aria-pressed",beats);
  $("scale").parentElement.hidden=beats;$("scale").value=t.scale;
  $("oct").textContent=beats?label(pitchFor(t)):"Oct "+t.octave;
  $("octDown").disabled=t.octave===0; $("octUp").disabled=t.octave===7;
  $("pages").innerHTML="<span>Bar</span>";
  for(let i=0;i<project.bars;i++) {
    const el=document.createElement("button"); el.textContent=i+1;
    el.setAttribute("aria-pressed",i===page);el.title="Go to bar "+(i+1);
    el.onclick=()=>seek(i*16);$("pages").append(el);
  }
  if(project.bars<4) {
    const el=document.createElement("button");icon(el,"plus","Duplicate this bar across all tracks");
    el.onclick=()=>{
      const count=project.tracks.reduce((n,a)=>n+a.notes.length+a.notes.filter(v=>v[0]>>4===page).length,0);
      if(count>8192) return notify("Note limit reached");
      mutate(()=>{
        for(const a of project.tracks) {
          const copy=a.notes.filter(n=>n[0]>>4===page).map(([s,...rest])=>[s%16+16*project.bars,...rest]);
          a.notes.push(...copy);
        }
        project.bars++;
      });
      seek((project.bars-1)*16);
    };
    $("pages").append(el);
  }
  if(project.bars>1) {
    const el=document.createElement("button"); icon(el,"minus","Remove current bar from all tracks");
    el.onclick=()=>{
      const index=page;
      ask("Remove bar "+(index+1)+" from all tracks?",null,"Remove",()=>{
        const resume=playing;
        pause(false);
        mutate(()=>{
          for(const a of project.tracks) {
            a.notes=a.notes.filter(n=>(n[0]>>4)!==index);
            for(const n of a.notes) if((n[0]>>4)>index)n[0]-=16;
          }
          project.bars--;page=Math.min(index,project.bars-1);step=page*16;
        });
        if(resume)play();
      });
    };
    $("pages").append(el);
  }
  grid.replaceChildren();
  grid.className=beats?"beats":pitch.length===12?"chromatic":"";
  const steps=Array.from({length:16},(_,i)=>page*16+i);
  grid.append(document.createElement("span"));
  for(const s of steps) {
    const el=cell(s%16+1,"head"+(s%4?"":" beat"),s,"Start at step "+(s%16+1));
    el.onclick=()=>seek(s);
  }
  for(const k of (beats?[pitchFor(t)]:pitch)) {
    const p=cell(beats?"Hit":label(k),"pitch"+(k%12===0?" root":""),null,"Play "+label(k));
    p.onclick=()=>audition(k);
    for(const s of steps) {
      const el=cell(beats?two(s%16+1):"","cell"+(s%8>=4?" alt":"")+(s%4===0&&s%16?" group":""),s,
        (beats?"Beat":label(k))+" step "+(s%16+1));
      el.dataset.key=k;
    }
  }
  if(beats) {
    const el=cell("Vel","pitch",null,"Set all velocities in bar to 100");
    el.onclick=()=>mutate(()=>t.notes.forEach(n=>{if(n[0]>>4===page)n[3]=100}));
    for(const s of steps) {
      const v=cell("","velocity"+(s%4===0&&s%16?" group":""),s,"Velocity at step "+(s%16+1));
      v.append(document.createElement("span")); v.title="Drag vertically to set velocity";
    }
  }
  const outside=t.notes.filter(n=>n[0]>>4===page&&!pitch.includes(n[2])).length;
  $("hint").textContent=beats?"Toggle a hit above or drag a velocity bar below.":
    outside?outside+" notes outside this pitch view. Change scale or octave to see them.":
    "Click to add or remove a note. Drag across steps to hold it.";
  $("length").textContent="1/16  ·  4/4  ·  "+project.bars+(project.bars===1?" bar":" bars");
  notes();position();
}
function notes() {
  const t=current(),beats=t.mode==="beats";
  for(const el of grid.querySelectorAll(".cell,.velocity")) {
    const s=+el.dataset.step,k=+el.dataset.key;
    const n=t.notes.find(n=>beats?s===n[0]:n[2]===k&&n[0]<=s&&s<n[0]+n[1]);
    if(el.classList.contains("velocity")) {
      el.firstChild.style.height=n?n[3]*100/127+"%":"0"; continue;
    }
    el.setAttribute("aria-pressed",!!n); el.classList.toggle("on",!!n);
    el.classList.toggle("held",!beats&&!!n&&n[0]<s);
    el.classList.toggle("link",!beats&&!!n&&s<n[0]+n[1]-1);
  }
}
let edit;
function pencil(el,y) {
  const t=current(),s=+el.dataset.step,k=+el.dataset.key;
  const beats=t.mode==="beats", velocity=el.classList.contains("velocity");
  if(!edit) {
    edit={before:snapshot(),start:s,velocity,k,seen:new Set()};
    edit.original=t.notes.find(n=>beats?s===n[0]:n[2]===k&&n[0]<=s&&s<n[0]+n[1]);
  }
  if(edit.velocity!==velocity)return;
  if(beats) {
    if(!velocity && edit.seen.has(s))return;
    edit.seen.add(s);
    const rows=t.notes.filter(n=>n[0]===s);
    const rect=el.getBoundingClientRect();
    const v=velocity?clamp(Math.round((rect.bottom-y)/rect.height*127),1,127):105;
    if(!velocity&&edit.original) t.notes=t.notes.filter(n=>n[0]!==s);
    else if(rows.length) { if(velocity)rows.forEach(n=>n[3]=v) }
    else {
      const key=pitchFor(t);
      for(const n of t.notes) if(n[2]===key&&n[0]<s&&n[0]+n[1]>s)n[1]=s-n[0];
      t.notes.push([s,1,key,v]); if(!playing)audition(key,v);
    }
  } else {
    if(edit.last===s) return;
    const old=edit.original;
    if(edit.last==null) {
      if(old)t.notes.splice(t.notes.indexOf(old),1);
      else if(!playing)audition(k);
    }
    edit.last=s;
    if(edit.note)t.notes.splice(t.notes.indexOf(edit.note),1);
    edit.note=null;
    if(!old||s!==edit.start) {
      let start=Math.min(old?.[0]??edit.start,s), end=Math.max(s,old?.[0]??edit.start)+1;
      for(const n of t.notes) if(n[2]===edit.k) {
        if(n[0]>edit.start) end=Math.min(end,n[0]);
        if(n[0]<edit.start) start=Math.max(start,n[0]+n[1]);
      }
      edit.note=[start,end-start,edit.k,old?.[3]??98];
      t.notes.push(edit.note);
    }
  }
  notes();
}
function endEdit() {
  if(!edit)return;
  if(project.tracks.reduce((a,t)=>a+t.notes.length,0)>8192) {
    project=JSON.parse(edit.before);paint();notify("Note limit reached");
  } else commit(edit.before);
  edit=null;
}
grid.onpointerdown=e=>{
  const el=e.target.closest(".cell,.velocity");
  if(!el || e.button!==0||edit)return;
  grid.setPointerCapture(e.pointerId);pencil(el,e.clientY);
};
grid.onpointermove=e=>{
  if(!edit||!grid.hasPointerCapture(e.pointerId))return;
  let el=document.elementFromPoint(e.clientX,e.clientY)?.closest(".cell,.velocity");
  if(edit.velocity&&!el?.matches(".velocity"))el=grid.querySelector('.velocity[data-step="'+edit.start+'"]');
  if(el)pencil(el,e.clientY);
};
grid.onlostpointercapture=endEdit;
grid.onclick=e=>{
  const el=e.target.closest(".cell,.velocity");
  if(!el||e.detail!==0)return;
  pencil(el,el.getBoundingClientRect().top+10);endEdit();
};
for(const mode of ["pattern","beats"])$(mode).onclick=()=>mutate(()=>current().mode=mode);
$("clear").onclick=()=>mutate(()=>current().notes=current().notes.filter(n=>n[0]>>4!==page));
for(const key of Object.keys(scales))$("scale").add(new Option(key,key));
$("scale").onchange=e=>mutate(()=>current().scale=e.target.value);
$("octDown").onclick=()=>mutate(()=>current().octave--);
$("octUp").onclick=()=>mutate(()=>current().octave++);
document.addEventListener("keydown",e=>{
  if($("ask").open||["INPUT","SELECT","TEXTAREA"].includes(e.target.tagName))return;
  if(e.key==="Escape")closePops();
  if(e.code==="Space") {e.preventDefault(); if(!e.repeat)play()}
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==="z") {
    e.preventDefault();$(e.shiftKey?"redo":"undo").click();
  }
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==="s") {e.preventDefault();save()}
});
function paint() {
  $("title").textContent=project.name; document.title=project.name+" • OpenDAW";
  $("bpm").value=project.bpm;
  $("editor").style.setProperty("--c",colors[project.sel%8]);
  $("sound").style.setProperty("--c",colors[project.sel%8]);
  historyButtons();trackList();controls();mapState();editor();levels();
}
try {project=validate(JSON.parse(localStorage.getItem(slot)))}catch {project=fresh(true)}
paint(); meter(0); clock();
new ResizeObserver(()=>{terrain();mapState()}).observe(map);
new ResizeObserver(scope).observe($("scope"));
