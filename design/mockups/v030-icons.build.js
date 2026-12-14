// Builds v030-icons.js (window.IC2) from the app's own Carbon icons and the ꙮ glyph. Usage: node v030-icons.build.js
const fs=require('fs'),path=require('path');
const dir=path.join(__dirname,'../../assets/icons/carbon');const map={};
for(const f of fs.readdirSync(dir).filter(f=>f.endsWith('.svg'))){
 const s=fs.readFileSync(path.join(dir,f),'utf8');const m=s.match(/<svg[^>]*>([\s\S]*)<\/svg>/);
 if(m)map[f.replace('.svg','')]=m[1].replace(/<title>[\s\S]*?<\/title>/g,'').replace(/<rect[^>]*id="_Transparent_Rectangle_"[^>]*\/>/g,'').trim();}
{const g=fs.readFileSync(path.join(__dirname,'../../assets/icon/seraphim.svg'),'utf8').match(/<svg[^>]*>([\s\S]*)<\/svg>/);if(g)map.seraphim=g[1].trim();}
fs.writeFileSync(path.join(__dirname,'v030-icons.js'),'const IC2='+JSON.stringify(map)+';\n');
console.log(Object.keys(map).length,'icons');
