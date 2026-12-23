import fs from "node:fs"
const used=Object.keys(JSON.parse(fs.readFileSync("package-lock.json")).packages)
const licenses=[]
for(const dir of used.filter(d=>d && !d.includes("esbuild"))) {
  const pkg=JSON.parse(fs.readFileSync(dir+"/package.json"))
  const filename=fs.readdirSync(dir).find(n=>/^licen[cs]e([.-]|$)/i.test(n))
  if (!filename) throw Error(dir)
  licenses.push(pkg.name+" "+pkg.version+"\n"+fs.readFileSync(dir+"/"+filename,"utf8"))
}
fs.writeFileSync("../Sources/Rain/Assets/Markdown/LICENSE",licenses.join("\n\n"))
