// Renders every Seraphim mockup state to ./png at 2x.  Usage: node render.js
const {chromium}=require('playwright');const path=require('path');const fs=require('fs');
const out=path.join(__dirname,'png');fs.mkdirSync(out,{recursive:true});
const W=1176,H=716,F='file://'+path.join(__dirname,'seraphim.html');
const shots=[
 ['01-graphical-interactive','v=j&bo=2'],['02-specs-only-info','v=k&bo=2'],['03-tabular','v=u'],
 ['04-dragging-guides','v=r'],['05-physical-apply-preview','v=s'],['06-keep-or-revert','v=h'],['06b-physical-size-setting','v=w'],['06c-staged-rotation','v=x',1356,716],['06d-supported-modes','v=z'],['06e-mirror','v=y'],['06f-cursor-locator','v=lc'],['06g-test-pattern','v=tp',904,484],['06h-info-link-copy','v=ii'],['06i-pattern-on','v=w&pat=1'],['06j-pattern-picker','v=ps&pat=img'],['06k-close-set-to-quit','v=j&close=quit&max=1'],['13a-audio-muted','v=j&mute=1'],['13b-audio-volume-menu','v=j&vol=open'],['13c-audio-output-menu','v=j&out=open'],['13d-audio-external-device','v=j&outdev=hs'],['13e-audio-tabular','v=u'],['13f-audio-external-muted','v=j&outdev=hs&mute=1'],['13g-audio-external-idle','v=j&outdev=hs&idle=1'],['13h-tabular-mirror','v=u&mir=1'],
 ['07-narrow-history','v=t',796,616],['08-changelog','v=n'],['09-manage-profiles','v=p'],
 ['10-widget-mode','v=m',930,290],['11-tray','v=q',900,480],
];
const settings=['preview','canvas','safety','window','profiles','shortcuts','about'];
(async()=>{const b=await chromium.launch();const p=await b.newPage({deviceScaleFactor:2});
 p.on('pageerror',e=>console.log('ERR',e.message));
 for(const [n,q,w=W,h=H] of shots){await p.setViewportSize({width:w,height:h});await p.goto(F+'?'+q);await p.screenshot({path:path.join(out,n+'.png')});}
 await p.setViewportSize({width:W,height:H});
 for(const [i,s] of settings.entries()){await p.goto(F+'?v=o&s='+s);const r=await p.$eval('.dlg',e=>{const b=e.getBoundingClientRect();return {x:b.x-1,y:b.y-1,width:b.width+2,height:b.height+2}});
  await p.screenshot({path:path.join(out,`12-settings-${i+1}-${s}.png`),clip:r});}
 await p.setViewportSize({width:900,height:2600});await p.goto(F+'?v=o&full=1');
 {const r=await p.$eval('.dlg',e=>{const b=e.getBoundingClientRect();return {x:b.x,y:b.y,width:b.width,height:b.height}});await p.screenshot({path:path.join(out,'12-settings-0-full.png'),clip:r});}
 await b.close();})();
