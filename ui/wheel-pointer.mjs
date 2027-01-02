// Keep selection synchronous. This angle is used only for painting the arrow.
export function followAngle(angle,target,ms){
  const delta=(target-angle+540)%360-180
  // A short time constant for small corrections, faster for a big flick.
  // Integrate by elapsed time so a high refresh rate doesn't slow rotation.
  const decay=Math.exp(-Math.max(0,ms)/27)
  const left=delta*decay/(1+Math.abs(delta)*(1-decay)/60)
  if(Math.abs(left)<.12)return target
  return (target-left+360)%360
}

export function createPointer(element){
  const reduced=matchMedia("(prefers-reduced-motion: reduce)")
  let shown=null,target=null,frame=null,stamp=0
  function draw(angle){
    shown=angle
    element.style.transform="rotate("+angle+"deg)"
  }
  function tick(time){
    frame=null
    draw(reduced.matches?target:followAngle(shown,target,time-stamp))
    stamp=time
    if(shown!==target)frame=requestAnimationFrame(tick)
  }
  return angle=>{
    if(angle===target)return
    target=angle
    if(angle===null||shown===null||reduced.matches){
      if(frame!==null)cancelAnimationFrame(frame)
      frame=null
      element.setAttribute("visibility",angle===null?"hidden":"visible")
      if(angle===null)shown=null
      else draw(angle)
    }else if(frame===null){
      stamp=performance.now()
      frame=requestAnimationFrame(tick)
    }
  }
}
