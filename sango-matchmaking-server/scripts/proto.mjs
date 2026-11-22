// Generates src/proto/{signaling,spectate}.{js,d.ts} from proto/*.proto for
// the Worker. A script rather than a shell one-liner so it runs the same on
// Windows. (The test scripts load the .proto files themselves instead.)
import { execSync } from "node:child_process";
import { mkdirSync } from "node:fs";

mkdirSync("src/proto", { recursive: true });
const run = (cmd) => execSync(cmd, { stdio: "inherit" });
for (const name of ["signaling", "spectate"]) {
  run(`npx pbjs -t static-module -w es6 -o src/proto/${name}.js proto/${name}.proto`);
  run(`npx pbts -o src/proto/${name}.d.ts src/proto/${name}.js`);
}
