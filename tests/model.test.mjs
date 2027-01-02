import test from "node:test"
import assert from "node:assert/strict"
import {chord, settings, lines,readTrack,readClock,roster,placement,pageOf,wheelAction,wheelDigit,releaseSlot} from "../ui/model.mjs"

test("key capture uses physical keys and rejects plain typing and reserved combinations",()=>{
  assert.equal(chord({code:"KeyA",ctrlKey:true,shiftKey:true}),"Ctrl+Shift+KeyA")
  assert.equal(chord({code:"Numpad3",altKey:true}),"Alt+Numpad3")
  assert.equal(chord({code:"Digit1",altKey:true}),"Alt+Digit1")
  for (const e of [{code:"KeyQ"},{code:"Digit0"},{code:"F12"},{code:"F4",altKey:true},{code:"Enter",ctrlKey:true}]) assert.equal(chord(e),null)
})
test("key capture supports Windows input without a physical scan code",()=>{
  assert.equal(chord({code:"",key:"f",ctrlKey:true,shiftKey:true}),"Ctrl+Shift+KeyF")
  assert.equal(chord({code:"Unidentified",key:"9",ctrlKey:true,altKey:true}),"Ctrl+Alt+Digit9")
  assert.equal(chord({key:"3",location:3,altKey:true}),"Alt+Numpad3")
  assert.equal(chord({key:"j",ctrlKey:true}),"Ctrl+KeyJ")
  assert.equal(chord({key:"Unidentified",keyCode:119,altKey:true}),null)
  assert.equal(chord({code:"KeyQ",key:"a",ctrlKey:true}),"Ctrl+KeyQ")
  for(const event of [{key:"F12"},{keyCode:123},{key:"F4",altKey:true},{key:"字",isComposing:true,ctrlKey:true},{key:"4"},{code:"Space",keyCode:119}]) assert.equal(chord(event),null)
})
test("F1 through F24 are never bound, including modified and legacy events",()=>{
  for(let n=1;n<=24;n++){
    for(const event of [{code:"F"+n},{key:"F"+n},{keyCode:111+n}]){
      assert.equal(chord(event),null)
      assert.equal(chord({...event,ctrlKey:true,altKey:true,shiftKey:true}),null)
    }
    for(const wheel of ["F"+n,"Ctrl+Alt+F"+n]){
      const cfg=settings({wheel,enabled:true})
      assert.equal(cfg.wheel,"Alt+Digit1")
      assert.equal(cfg.enabled,true)
    }
  }
  assert.equal(settings({wheel:"F8",enabled:false}).enabled,false)
  assert.equal(settings({wheel:"Alt+KeyF",enabled:true}).wheel,"Alt+KeyF")
  assert.equal(settings({wheel:"Ctrl+Shift+Numpad7",enabled:true}).wheel,"Ctrl+Shift+Numpad7")
})
test("migration retains overlay settings without registering direct-play keys",()=>{
  const s=settings({x:71,mode:"speakers",bot:true,enabled:true,rows:[{key:"F9",action:"server:uwu_102"}]})
  assert.deepEqual(s,{x:71,y:50,mode:"speakers",bot:true,self:false,enabled:false,wheel:"Alt+Digit1"})
  assert.deepEqual(settings({mode:"unknown",x:NaN,y:-2}),settings())
  assert.equal(settings({enabled:true,wheel:"Ctrl+KeyR"}).enabled,true)
})
test("wheel wraps in both directions and empty slots never play",()=>{
  const list=Array.from({length:17},(_,i)=>({key:"server:"+i}))
  assert.deepEqual(pageOf(list,-1),{count:3,page:2,slots:list.slice(16)})
  assert.equal(pageOf(list,3).page,0)
  assert.deepEqual(pageOf([],8),{count:1,page:0,slots:[]})
  assert.equal(wheelAction({...pageOf(list,2),broadcast:true},2,list,true,true),null)
})
test("wheel pagination preserves the selected direction across partial and full pages",()=>{
  const session=0x80000003
  for(const length of [0,1,7,8,9,15,16,17,27,32,63,64,65,129,512]){
    const library=Array.from({length},(_,i)=>({key:(i%2?"local:":"server:")+i}))
    const count=Math.max(1,Math.ceil(length/8))
    const wheel={session,hold:true,broadcast:false,...pageOf(library,0)}
    let page=0
    for(const distance of [-1,1,3,-2,0,2*count,-3*count,1,1,-1,-1,-1,1]){
      Object.assign(wheel,pageOf(library,wheel.page+distance))
      page=((page+distance)%count+count)%count
      assert.equal(wheel.page,page)
      assert.equal(wheel.count,count)
      for(let slot=1;slot<=8;slot++){
        const target=library[page*8+slot-1]
        const code=releaseSlot(wheel,session,slot)
        assert.equal(code,target?slot:9)
        assert.equal(releaseSlot(wheel,session-1,slot),null)
        assert.deepEqual(wheelAction(wheel,code,library,true,false),target?{type:"play",key:target.key}:null)
      }
    }
  }
})
test("manual preview accepts plain digits on either keyboard",()=>{
  const list=Array.from({length:16},(_,i)=>({key:"server:"+i}))
  const state={...pageOf(list,1),broadcast:false}
  for(const prefix of ["Digit","Numpad"]){
    for(let n=1;n<=8;n++){
      const event={code:prefix+n,key:String(n)}
      const slot=wheelDigit(event)
      assert.deepEqual(wheelAction(state,slot,list,true,false),{type:"play",key:list[7+n].key})
      for(const flag of ["ctrlKey","altKey","metaKey","shiftKey","repeat","isComposing"]){
        assert.equal(wheelDigit({...event,[flag]:true}),null)
      }
    }
    assert.equal(wheelDigit({code:prefix+"0",key:"0"}),0)
    assert.equal(wheelDigit({code:prefix+"9",key:"9"}),null)
  }
  assert.equal(wheelDigit({code:"Numpad1",key:"End"}),null)
  assert.equal(wheelDigit({code:"F1",key:"F1"}),null)
})
test("a hold release only commits a valid current slot once, never a stop",()=>{
  const library=Array.from({length:10},(_,i)=>({key:"server:"+i}))
  const session=0x80000001
  const wheel={...pageOf(library,0),hold:true,session,broadcast:true}
  assert.equal(releaseSlot(wheel,session-1,1),null)
  assert.equal(releaseSlot({...wheel,hold:false},session,1),null)
  assert.equal(releaseSlot(null,session,1),null)
  for(const slot of [0,-1,9,1.5,null])assert.equal(releaseSlot(wheel,session,slot),9)
  Object.assign(wheel,pageOf(library,1))
  assert.equal(releaseSlot(wheel,session,3),9)
  const code=releaseSlot(wheel,session,2)
  assert.deepEqual(wheelAction(wheel,code,library,true,true),{type:"play",key:"server:9"})
  assert.equal(wheelAction({...wheel,preview:true},code,library,true,true),null)
  assert.equal(wheelAction(wheel,code,library,true,false),null)
})
test("selection respects page, route, preview, deleted sounds and disconnect",()=>{
  const list=[{key:"server:bot"},{key:"local:loc_12"}]
  const state={...pageOf(list,0),broadcast:false}
  assert.deepEqual(wheelAction(state,2,list,true,false),{type:"play",key:"local:loc_12"})
  assert.deepEqual(wheelAction(state,0,list,true,false),{type:"stop"})
  assert.equal(wheelAction(state,1,[],true,false),null)
  assert.equal(wheelAction(state,1,list,false,false),null)
  assert.equal(wheelAction(state,1,list,true,true),null)
  assert.equal(wheelAction({...state,preview:true},1,list,true,false),null)
})
test("map drag clamps positions within available space",()=>{
  assert.deepEqual(placement(-10,212,220,150),{x:0,y:100})
  assert.deepEqual(placement(110,75,220,150),{x:50,y:50})
})
test("only display fields reach the voice window",()=>{
  const m={id:1,name:"小明",uid:"private",speaking:true,muted:true}
  const frame=roster({members:Array(8).fill(m),extra:2})
  assert.equal(frame.members.length,6)
  assert.deepEqual(frame.members[0],{name:"小明",speaking:false,muted:true})
  assert.equal(roster({members:[]}),null)
})
const track=readTrack({trackId:"song",title:"曲名",artist:"歌手",lyrics:[
  {timeMs:5500,text:"第二句"},{timeMs:1000,text:"第一句",translation:"译文"}, {timeMs:-100,text:"meta"}
]})
const clock=readClock({trackId:"song",timestamp:1000,positionMs:0,playing:true},track)
test("sync uses the same 350ms lead, translations, dual lines and pause",()=>{
  assert.deepEqual(lines(track,clock,1649,{dual:true,bilingual:true}),["曲名","歌手"])
  assert.deepEqual(lines(track,clock,1649,{dual:true}),["曲名","第一句"])
  assert.deepEqual(lines(track,clock,1650,{dual:true,bilingual:true}),["第一句","译文"])
  assert.deepEqual(lines(track,clock,2000,{dual:true}),["第一句","第二句"])
  assert.deepEqual(lines(track,clock,6150,{dual:false}),["第二句",""])
  assert.deepEqual(lines(track,{...clock,playing:false,positionMs:1000},9500,{dual:false}),["第一句",""])
})
test("stale clocks and mismatched songs never drive lyric updates",()=>{
  assert.equal(readClock({...clock,trackId:"other"},track),null)
  assert.deepEqual(lines(track,clock,20000,{}),["",""])
  assert.equal(readTrack({trackId:"id",lyrics:Array(5001)}),null)
})
