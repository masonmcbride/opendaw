"use strict";
const $ = id => document.getElementById(id);
const clamp = (x, lo, hi) => Math.max(lo, Math.min(x, hi));
const wasm = new WebAssembly.Instance(
  new WebAssembly.Module(Uint8Array.from(atob(binary), c => c.charCodeAt(0))),
  { env: { wave: Math.sin, power: x => 2 ** x } }
).exports;
const names = ["Pad","Lead","Bell","Bass","Keys","Pluck","Kick","Snare","Hats"];
const centers = names.map((_,i) => [wasm.center(i) >> 10, wasm.center(i) % 1024]);
function weights(x,y) { return new Float64Array(wasm.memory.buffer, wasm.weights(x,y),9) }
function region(t) {
  const w=weights(t.x,t.y);
  return w.indexOf(Math.max(...w));
}
const rate=48000, tempo=()=>Math.round(60000000/project.bpm);
const frame = step => Math.round(step*tempo()*.012);
const audible = t => !t.mute && (t.solo || !project.tracks.some(other=>other.solo));
const level = t => audible(t) ? Math.round(project.master*t.volume/100) : 0;
const argsFor = (t,key,velocity,hold,volume) =>
  [t.x,t.y,volume,t.pan,t.tone,t.decay,key,velocity,hold];

// All voices, including the oscilloscope, go through the Rust implementation.
function samples(args, length, read) {
  for(let i=0;i<length;i+=2048) {
    const n=Math.min(2048,length-i);
    const start=wasm.synth(...args,i,n);
    read(new Float64Array(wasm.memory.buffer,start,n*2),i);
  }
}
function duration(args) { return args[8]+wasm.synth(...args,0,0) }

let ctx, analyser, meterData, master, previewSource;
let playing=false, looping=true, step=0, next=0, nextTime=0, scheduleTimer;
let queue=[], active=new Set(), buffers=new Map(), strips=new Map();
function audio() {
  if(!ctx) {
    ctx=new AudioContext({latencyHint:"interactive"});
    analyser=ctx.createAnalyser(); analyser.fftSize=1024;
    meterData=new Float32Array(analyser.fftSize);
    master=ctx.createGain();
    master.connect(analyser).connect(ctx.destination);
    master.gain.value=project.master/100;
  }
  if(ctx.state!=="running") ctx.resume();
}
function levels() {
  if(!ctx) return;
  master.gain.setTargetAtTime(project.master/100,ctx.currentTime,.007);
  for(const [id,g] of strips) {
    const t=project.tracks.find(t=>t.id===id);
    g.gain.setTargetAtTime(t && audible(t)?t.volume/100:0,ctx.currentTime,.007);
  }
}
function fade(voice) {
  if(!voice || !active.has(voice)) return;
  voice.g.gain.setTargetAtTime(0,ctx.currentTime,.006);
  voice.node.stop(ctx.currentTime+.035);
}
function trigger(t,key,velocity,hold,when,preview=false,glide=false) {
  const args=argsFor(t,key,velocity,hold,100), hash=args.join("/");
  let buffer=buffers.get(hash);
  if(!buffer) {
    const len=duration(args);
    buffer=ctx.createBuffer(2,len,rate);
    const left=buffer.getChannelData(0), right=buffer.getChannelData(1);
    samples(args,len,(data,i)=>{
      for(let j=0;j<data.length;j+=2,i++) { left[i]=data[j]; right[i]=data[j+1] }
    });
    if(!preview) {
      if(buffers.size>=48) buffers.delete(buffers.keys().next().value);
      buffers.set(hash,buffer);
    }
  }
  const node=ctx.createBufferSource(), g=ctx.createGain(), voice={node,g,preview,id:t.id};
  let offset=0;
  node.buffer=buffer;
  node.connect(g);
  if(preview) {
    // Align successive buffers to the same oscillator phase as the cursor
    // moves. Re-strike decaying sounds periodically so drums remain audible.
    when=ctx.currentTime;
    if(glide && active.has(previewSource) && previewSource.id===t.id && previewSource.key===key) {
      const age=when-previewSource.origin;
      if(age<.40-.25*t.y/1000)offset=age;
    }
    fade(previewSource); previewSource=voice;
    Object.assign(voice,{origin:when-offset,key,x:t.x,y:t.y});
    if(offset) {
      g.gain.value=0;
      g.gain.setTargetAtTime(t.volume/100,when,.006);
    } else g.gain.value=t.volume/100;
    g.connect(master);
  } else {
    if(!strips.has(t.id)) {
      const strip=ctx.createGain();
      strip.gain.value=audible(t)?t.volume/100:0;
      strip.connect(master); strips.set(t.id,strip);
    }
    g.connect(strips.get(t.id));
  }
  active.add(voice);
  node.onended=()=>{active.delete(voice); g.disconnect(); node.disconnect()};
  node.start(when,offset);
}
function audition(key,velocity=106,glide=false) {
  audio();
  const t=current();
  trigger(t,key??pitchFor(t),velocity,Math.round(.42*rate),ctx.currentTime,true,glide);
}
function schedule() {
  while(playing && nextTime<ctx.currentTime+.095) {
    if(next>=project.bars*16) {
      if(!looping) break;
      next=0;
    }
    if(nextTime>=ctx.currentTime-.03) {
      for(const t of project.tracks) {
        if(!audible(t)) continue;
        for(const [s,len,key,v] of t.notes) {
          if(s===next) trigger(t,key,v,frame(s+len)-frame(s),nextTime);
        }
      }
      queue.push([nextTime,next]);
    }
    nextTime+=tempo()/4000000;
    next++;
  }
}
function play() {
  if(playing) { pause(false); return }
  audio(); playing=true; next=step; nextTime=ctx.currentTime+.04;
  schedule(); scheduleTimer=setInterval(schedule,22);
  icon($("play"),"pause","Pause (Space)");
}
function pause(rewind=true,cut=true) {
  clearInterval(scheduleTimer); playing=false; queue=[];
  if(cut) for(const voice of active) fade(voice);
  if(rewind) {step=0; if(page!==0) {page=0; editor()} }
  position();
  icon($("play"),"play","Play (Space)");
}
function seek(n) {
  const resume=playing;
  pause(false); step=n; page=Math.floor(n/16);
  editor(); position(); if(resume) play();
}
function clock() {
  if(playing) {
    while(queue.length && queue[0][0]<=ctx.currentTime) {
      step=queue.shift()[1];
      if(Math.floor(step/16)!==page) {endEdit();page=Math.floor(step/16);editor()}
      position();
    }
    if(!looping && next>=project.bars*16 && ctx.currentTime>=nextTime) pause(true,false);
  }
  if(analyser) {
    analyser.getFloatTimeDomainData(meterData);
    let peak=0;
    for(const v of meterData) peak=Math.max(peak,Math.abs(v));
    meter(peak);
  }
  requestAnimationFrame(clock);
}

// Render directly into a floating-point stereo WAV. The 58-byte header and
// tick rounding match the native OD1 exporter.
async function bounce() {
  const tasks=[];
  let frames=frame(project.bars*16);
  for(const t of project.tracks) for(const [s,len,key,v] of t.notes) {
    const a=argsFor(t,key,v,frame(s+len)-frame(s),level(t));
    const n=duration(a);
    tasks.push([a,frame(s),n]); frames=Math.max(frames,frame(s)+n);
  }
  if(!tasks.some(([a])=>a[2])) return notify("Add notes to an audible track first");
  const file=project.name+".wav";
  const sum=new Float64Array(frames*2);
  let last=performance.now();
  for(let j=0;j<tasks.length;j++) {
    const [args,offset,len]=tasks[j];
    if(args[2]) samples(args,len,(data,i)=>{
      let at=(offset+i)*2;
      for(let k=0;k<data.length;k++) sum[at++]+=data[k];
    });
    if(performance.now()-last>60) {
      notify("Rendering "+Math.round(100*j/tasks.length)+"%");
      await new Promise(r=>setTimeout(r,0)); last=performance.now();
    }
  }
  const b=new ArrayBuffer(58+frames*8), d=new DataView(b);
  const str=(i,v)=>[...v].forEach((c,k)=>d.setUint8(i+k,c.charCodeAt(0)));
  const u32=(i,n)=>d.setUint32(i,n,true), u16=(i,n)=>d.setUint16(i,n,true);
  str(0,"RIFF");u32(4,b.byteLength-8);str(8,"WAVEfmt ");u32(16,18);
  u16(20,3);u16(22,2);u32(24,rate);u32(28,rate*8);u16(32,8);u16(34,32);
  str(38,"fact");u32(42,4);u32(46,frames);str(50,"data");u32(54,frames*8);
  for(let i=0;i<sum.length;i++) d.setFloat32(58+4*i,sum[i],true);
  download(file,b,"audio/wav");
  notify("Exported "+file);
}
