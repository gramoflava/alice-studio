import { spawn } from "node:child_process"
import path from "node:path"

export function runController(directory, args) {
  return runAliceCli(directory, ["controller", ...args])
}

// The humanized seam: one plain-language line on stdout, progress on stderr.
// OpenCode tools must never feed progress back to Alice: the writer-facing
// result is the controller's only authoritative status signal.
export function runRespond(directory, args) {
  return runAliceCli(directory, ["respond", ...args])
}

function runAliceCli(directory, cliArgs) {
  return new Promise((resolve, reject) => {
    const project = directory || process.cwd()
    const command = path.resolve(project, "alice-cli")
    const child = spawn(command, cliArgs, {
      cwd: project,
      env: process.env,
      stdio: ["ignore", "pipe", "pipe"],
    })
    let stdout = ""
    let stderr = ""
    child.stdout.setEncoding("utf8")
    child.stderr.setEncoding("utf8")
    child.stdout.on("data", (chunk) => { stdout += chunk })
    child.stderr.on("data", (chunk) => { stderr += chunk })
    child.on("error", reject)
    child.on("close", (code) => {
      if (code !== 0 && !stdout.trim()) {
        reject(new Error(stderr.trim() || `alice-cli exited with status ${code}`))
        return
      }
      resolve(stdout)
    })
  })
}
