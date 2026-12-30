// 只在设计稿变更后运行。普通的 Cargo 构建直接读取已导出的 PNG 和 ICO。
const fs = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "..");
const { Resvg } = require(require.resolve("@resvg/resvg-js", {
    paths: [path.join(root, "target/brand-studio")],
}));
const dir = path.join(root, "assets/icons");
const read = (name) => fs.readFileSync(path.join(dir, name + ".svg"), "utf8").trim();
const write = (file, bytes) => fs.writeFileSync(path.join(dir, file), bytes);
const render = (svg, value) => new Resvg(svg, { fitTo: { mode: "width", value } }).render().asPng();
const mark = read("rustpulse");
const ink = "#104547";
const sample = "#DB6039";

// Windows 图标使用不随桌面背景变化的底色。小尺寸加粗折线并加大采样点。
function application(size) {
    const small = size <= 24;
    let body = mark.slice(mark.indexOf("<defs>"), mark.lastIndexOf("</svg>"))
        .replaceAll(ink, "#FFF9ED").replaceAll(sample, "#FC7B42");
    if (small) {
        body = body.replace('stroke-width="5"', 'stroke-width="7"')
            .replace('x="40" y="19" width="11" height="11"', 'x="38" y="17.5" width="14" height="14"');
    }
    const box = small ? "translate(7 7) scale(.78125)" : "translate(8 8) scale(.75)";
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="256" height="256">
  <title>RustPulse</title>
  <rect width="64" height="64" rx="14.5" fill="${ink}"/>
  <g transform="${box}">${body}</g>
</svg>\n`;
}

// ICONDIR 后接图像目录，再依次写入各个尺寸的 32 位 PNG。
function windowsIcon(sizes) {
    const index = Buffer.alloc(6 + 16 * sizes.length);
    index.writeUInt16LE(1, 2);
    index.writeUInt16LE(sizes.length, 4);
    let offset = index.length;
    const frames = sizes.map((size, i) => {
        const data = render(application(size), size);
        const pos = 6 + i * 16;
        index[pos] = index[pos + 1] = size === 256 ? 0 : size;
        index.writeUInt16LE(1, pos + 4);
        index.writeUInt16LE(32, pos + 6);
        index.writeUInt32LE(data.length, pos + 8);
        index.writeUInt32LE(offset, pos + 12);
        offset += data.length;
        return data;
    });
    return Buffer.concat([index, ...frames]);
}

// 第一行为主体，第二行为采样点，分别由 egui 按当前主题着色。
const pages = ["processes", "performance", "system", "network", "alerts", "lifecycle", "daily", "history", "device"];
const symbols = [mark, ...pages.map((name) => read("pages/" + name))];
// 150% 缩放时，20 点的侧栏图标正好对应第二级 30 像素的纹理。
const side = 120;
const width = symbols.length * side;
const masks = [ink, sample].map((color, row) => symbols.map((svg, col) => {
    if (!svg.includes(ink) || !svg.includes(sample)) throw new Error("缺少图标图层 " + col);
    return svg.replace(/<svg [^>]*?viewBox=/, `<svg x="${col * side}" y="${row * side}" width="${side}" height="${side}" viewBox=`)
        .replaceAll(ink, color === ink ? "white" : "none")
        .replaceAll(sample, color === sample ? "white" : "none");
}).join("")).join("");
const sheet = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${2 * side}">${masks}</svg>`;
write("symbols.png", render(sheet, width));
write("rustpulse.png", render(application(256), 256));
write("rustpulse.ico", windowsIcon([16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]));
