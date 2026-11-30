// Renders the v0.3.0 mockups (v030.html) to ./png/v030-*.png at 2x. Usage: node v030-render.js
const {chromium}=require('playwright');const path=require('path');const fs=require('fs');
const out=path.join(__dirname,'png');fs.mkdirSync(out,{recursive:true});
const F='file://'+path.join(__dirname,'v030.html');
const shots=[['canvas',1240,820],['fps',1060,380],['patterns',1000,1460],['wide',1160,340],['screen',940,620],['menu',760,440],['tabular',1240,560],['identify',960,380],['settings',1100,780],['revert',1100,500],['soundboard',560,660],['debug',1100,780]];
(async()=>{const b=await chromium.launch();const p=await b.newPage({deviceScaleFactor:2});
 p.on('pageerror',e=>console.log('ERR',e.message));
 for(const [s,w,h] of shots){await p.setViewportSize({width:w,height:h});await p.goto(F+'?s='+s);await p.waitForTimeout(100);
  await p.screenshot({path:path.join(out,`v030-${s}.png`),fullPage:true});console.log('ok',s);}
 await b.close();})();
