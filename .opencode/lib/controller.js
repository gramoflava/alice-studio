import { spawn } from "node:child_process"
import path from "node:path"

export function runController(directory, args) {
  return runAlice(directory, ["controller", ...args])
}

// The humanized seam: one plain-language line on stdout, progress on stderr.
export function runRespond(directory, args) {
  return runAlice(directory, ["respond", ...args])
}

function runAlice(directory, cliArgs) {
  return new Promise((resolve, reject) => {
    const project = directory || process.cwd()
    const command = path.resolve(project, "Alice")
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
    child.on("close", () => resolve(stdout + stderr))
  })
}
