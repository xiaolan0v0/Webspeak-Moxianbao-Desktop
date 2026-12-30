const bus=new BroadcastChannel("mxb.desktop.v1")
const roster=document.getElementById("roster")
const colors=["#164b9b","#59359c","#136448","#9b4217","#9e245b"]
function row(name){
  const member=document.createElement("div"),avatar=document.createElement("b"),label=document.createElement("span"),nick=document.createElement("bdi")
  member.className="member"
  avatar.textContent=Array.from(name)[0]
  const hash=Array.from(name).reduce((n,ch)=>(n*31+ch.charCodeAt(0))|0,0)
  avatar.style.backgroundColor=colors[Math.abs(hash)%colors.length]
  label.className="badge";nick.textContent=name
  label.append(nick);member.append(avatar,label)
  return member
}
function draw(data){
  document.body.hidden=!data.frame
  if(!data.frame){roster.replaceChildren();return}
  const {x,y,frame}=data
  Object.assign(roster.style,{left:x+"%",top:y+"%",transform:"translate(-"+x+"%,-"+y+"%)"})
  roster.classList.toggle("right",x>50)
  frame.members.forEach((m,i)=>{
    let el=roster.children[i]
    if(el?.querySelector("bdi")?.textContent!==m.name){
      const next=row(m.name)
      if(el)el.replaceWith(next)
      else roster.append(next)
      el=next
    }
    const state=m.muted?"闭麦":m.speaking?"发言中":""
    if(el.dataset.state===state)return
    el.dataset.state=state;el.classList.toggle("talking",!!m.speaking)
    el.querySelector("svg")?.remove()
    if(!state)return
    const icon=document.createElementNS("http://www.w3.org/2000/svg","svg")
    icon.setAttribute("aria-label",state);icon.setAttribute("viewBox","0 0 24 24")
    icon.innerHTML=m.muted?'<path d="M2 2l20 20M9 9v2a3 3 0 0 0 4.5 2.6M15 9V5a3 3 0 0 0-5.7-1.25M5 10v1a7 7 0 0 0 12 5M19 12v-2M12 18v4M9 22h6"/>':
       '<path d="M3 6v12"/><path d="M9 3v18"/><path d="M15 4v16"/><path d="M21 7v10"/>'
    el.lastElementChild.append(icon)
  })
  while(roster.children.length>frame.members.length)roster.lastElementChild.remove()
  if(frame.extra){
    const more=document.createElement("span");more.className="more";more.textContent="+"+frame.extra;roster.append(more)
  }
}
let last=0
bus.onmessage=({data})=>{if(data.kind==="voice"){last=Date.now();draw(data)}}
setInterval(()=>{if(Date.now()-last>15000)document.body.hidden=true},2000)
bus.postMessage({ready:"voice"})
