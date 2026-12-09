// Renders remote.html's screens at 2x into a folder you name (not the repository:
// rendered proposals go stale; the HTML is the source). Usage: node remote-render.js <dir>
const {chromium}=require('playwright');const path=require('path');const fs=require('fs');
const out=process.argv[2];if(!out){console.error('usage: node remote-render.js <dir>');process.exit(2);}
fs.mkdirSync(out,{recursive:true});
const F='file://'+path.join(__dirname,'remote.html');
const shots=[['desk',1290,800],['devices',940,700],['phone-pin',900,940],['phone',900,940],['phone-more',900,940],['phone-files',900,940],['tablet',1250,900],['states',1060,720]];
(async()=>{const b=await chromium.launch();const p=await b.newPage({deviceScaleFactor:2});
 p.on('pageerror',e=>console.log('ERR',e.message));
 for(const [s,w,h] of shots){await p.setViewportSize({width:w,height:h});await p.goto(F+'?s='+s);await p.waitForTimeout(150);
  await p.screenshot({path:path.join(out,`remote-${s}.png`),fullPage:true});console.log('ok',s);}
 await b.close();})();
