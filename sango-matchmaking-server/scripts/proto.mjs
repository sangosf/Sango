// Generates src/proto/signaling.{js,d.ts} from proto/signaling.proto for
// the Worker. A script rather than a shell one-liner so it runs the same on
// Windows. (The test script loads the .proto itself instead.)
import { execSync } from "node:child_process";
import { mkdirSync } from "node:fs";

mkdirSync("src/proto", { recursive: true });
const run = (cmd) => execSync(cmd, { stdio: "inherit" });
run("npx pbjs -t static-module -w es6 -o src/proto/signaling.js proto/signaling.proto");
run("npx pbts -o src/proto/signaling.d.ts src/proto/signaling.js");
