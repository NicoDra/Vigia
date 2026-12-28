// npm install --prefix .tools/design --no-save @lobehub/icons-static-svg@1.107.0 lucide-static@0.468.0 @resvg/resvg-js@2.6.2
const fs = require('node:fs');
const root = '.tools/design/node_modules';
const { Resvg } = require('../../.tools/design/node_modules/@resvg/resvg-js');
const out = 'assets/ui';
fs.mkdirSync(out, {recursive:true});
fs.copyFileSync(`${root}/lucide-static/LICENSE`,`${out}/Lucide-LICENSE`);
const names = ['openai','claude-color','kimi-color','antigravity-color','refresh-cw','settings','arrow-left','chevron-down','arrow-up-right','clock-3','check','plus','triangle-alert','eye-off','users','monitor','flask-conical','chevron-right','circle-check','loader-circle','horizontal','simbolo'];
for (let [i,name] of names.entries()) {
    const dir = i < 4 ? `${root}/@lobehub/icons-static-svg/icons` : `${root}/lucide-static/icons`;
    for (const theme of ['dark','light']) {
        const color = i < 4 ? (theme==='dark'?'#FFFFFF':'#102B31') : (theme==='dark'?'#D5E9E4':'#294A50');
        const file = i>=20 ? `brand/vigia/logos/${name}-${theme==='dark'?'menta':'noche'}.svg` : `${dir}/${name}.svg`;
        let svg = fs.readFileSync(file,'utf8').replaceAll('currentColor',color).replaceAll('1em','24');
        if (i<4 && !svg.split('>')[0].includes('fill=')) svg=svg.replace('<svg ',`<svg fill="${color}" `);
        // Rasterize once, offline. The Windows build embeds only this compact sprite set.
        const size = i===20 ? 96 : i===21 ? 48 : i<4 ? 24 : 16;
        for (const scale of [1,1.25,1.5,2]) {
            const image = new Resvg(svg,{fitTo:{mode:'width',value:size*scale}}).render();
            fs.writeFileSync(`${out}/${theme}-${i}-${100*scale}.png`,image.asPng());
        }
    }
}
