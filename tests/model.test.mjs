import test from "node:test"
import assert from "node:assert/strict"
import {chord, validateBindings, lines,readTrack,readClock,roster} from "../ui/model.mjs"

test("key capture uses physical keys and rejects plain typing and reserved combinations",()=>{
  assert.equal(chord({code:"KeyA",ctrlKey:true,shiftKey:true}),"Ctrl+Shift+KeyA")
  assert.equal(chord({code:"Numpad3",altKey:true}),"Alt+Numpad3")
  assert.equal(chord({code:"F8"}),"F8")
  for (const e of [{code:"KeyQ"},{code:"Digit0"},{code:"F12"},{code:"F4",altKey:true},{code:"Enter",ctrlKey:true}]) assert.equal(chord(e),null)
})
test("key capture supports Windows input without a physical scan code",()=>{
  assert.equal(chord({code:"", key:"F9",ctrlKey:true,shiftKey:true}),"Ctrl+Shift+F9")
  assert.equal(chord({code:"Unidentified",key:"9",ctrlKey:true,altKey:true}),"Ctrl+Alt+Digit9")
  assert.equal(chord({key:"3",location:3,altKey:true}),"Alt+Numpad3")
  assert.equal(chord({key:"j",ctrlKey:true}),"Ctrl+KeyJ")
  assert.equal(chord({key:"Unidentified",keyCode:119}),"F8")
  assert.equal(chord({code:"KeyQ",key:"a",ctrlKey:true}),"Ctrl+KeyQ")
  for(const event of [{key:"F12"},{keyCode:123},{key:"F4",altKey:true},{key:"字",isComposing:true,ctrlKey:true},{key:"4"},{code:"Space",keyCode:119}]) assert.equal(chord(event),null)
})
test("stable sound IDs, stop and duplicate rejection",()=>{
  const rows=[{key:"Ctrl+Digit1",action:"server:uwu_102"},{key:"Alt+KeyX",action:"local:loc_12"},{key:"F8",action:"stop"}]
  assert.deepEqual(validateBindings(rows),["Ctrl+Digit1","Alt+KeyX","F8"])
  assert.throws(()=>validateBindings([...rows,rows[0]]))
  assert.throws(()=>validateBindings([{key:"F8",action:"lib:track"}]))
  assert.throws(()=>validateBindings([{key:"",action:"stop"}]))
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
  assert.deepEqual(lines(track,clock,1649,{dual:true}),["曲名","歌手"])
  assert.deepEqual(lines(track,clock,1650,{dual:true,bilingual:true}),["第一句","译文"])
  assert.deepEqual(lines(track,clock,2000,{dual:true}),["第一句","第二句"])
  assert.deepEqual(lines(track,clock,6150,{dual:false}),["第二句",""])
  assert.deepEqual(lines(track,{...clock,playing:false,positionMs:1000},9500,{dual:false}),["第一句",""])
})
test("stale clocks and mismatched songs never drive lyric updates",()=>{
  assert.equal(readClock({...clock,trackId:"other"},track),null)
  assert.deepEqual(lines(track,clock,20000,{}),["等待播放",""])
  assert.equal(readTrack({trackId:"id",lyrics:Array(5001)}),null)
})
