import test from "node:test"
import assert from "node:assert/strict"
import {followAngle,createPointer} from "../ui/wheel-pointer.mjs"

const gap=(from,to)=>(to-from+540)%360-180

test("rotation takes the shortest arc through twelve o'clock in either direction",()=>{
  for(const [start,end] of [[358,4],[2,355],[352,28],[12,303]]){
    let angle=start
    for(let i=0;i<60&&angle!==end;i++){
      const next=followAngle(angle,end,1000/144)
      assert.equal(Math.sign(gap(angle,next)),Math.sign(gap(angle,end)))
      assert.ok(Math.abs(gap(next,end))<Math.abs(gap(angle,end)))
      angle=next
    }
    assert.equal(angle,end)
  }
})

test("elapsed time determines progress across refresh rates",()=>{
  const expected=followAngle(15,85,50)
  for(const frames of [3,6,7,12]){
    let angle=15
    for(let i=0;i<frames;i++)angle=followAngle(angle,85,50/frames)
    assert.ok(Math.abs(expected-angle)<1e-8)
  }
  assert.ok(expected>78&&expected<85)
  assert.equal(followAngle(70,330,500),330)
})

test("a half turn tracks the hand through either side and settles at the bottom",()=>{
  for(const hz of [60,120,144,240]){
    for(const direction of [1,-1]){
      const frames=hz/2
      let arrow=0
      for(let i=1;i<=frames;i++){
        const target=(360+direction*180*i/frames)%360
        const next=followAngle(arrow,target,1000/hz)
        assert.ok(direction*gap(arrow,next)>0)
        assert.ok(Math.abs(gap(next,target))<6)
        arrow=next
      }
      assert.ok(Math.abs(gap(followAngle(arrow,180,50),180))<.4)
    }
  }
})

test("first aim is immediate, turns retarget without a queue, neutral stops the animation",()=>{
  let seq=0,visible
  const callbacks=new Map(),element={style:{},setAttribute:(_,v)=>{visible=v}}
  const preference={matches:false}
  const saved={}
  const mocks={
    matchMedia:()=>preference,
    requestAnimationFrame:callback=>{callbacks.set(++seq,callback);return seq},
    cancelAnimationFrame:id=>callbacks.delete(id)
  }
  for(const key of Object.keys(mocks)){saved[key]=globalThis[key];globalThis[key]=mocks[key]}
  try{
    const point=createPointer(element)
    point(90)
    assert.equal(visible,"visible")
    assert.equal(element.style.transform,"rotate(90deg)")
    assert.equal(callbacks.size,0)
    point(120)
    point(80)
    assert.equal(callbacks.size,1)
    const [id,frame]=callbacks.entries().next().value
    callbacks.delete(id)
    frame(performance.now()+12)
    const angle=parseFloat(element.style.transform.slice(7))
    assert.ok(angle>80&&angle<90)
    point(null)
    assert.equal(visible,"hidden")
    assert.equal(callbacks.size,0)
    point(270)
    assert.equal(element.style.transform,"rotate(270deg)")
    preference.matches=true
    point(180)
    assert.equal(element.style.transform,"rotate(180deg)")
    assert.equal(callbacks.size,0)
  }finally{
    for(const [key,value] of Object.entries(saved)){
      if(value===undefined)delete globalThis[key]
      else globalThis[key]=value
    }
  }
})
