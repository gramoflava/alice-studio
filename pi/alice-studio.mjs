// Alice Studio — Pi extension (proof of concept).
//
// Every tool is a thin wrapper over `./Alice respond <verb> ...`, which returns
// one plain-language line (controller progress goes to stderr). The model's only
// job is to pick the right tool from the writer's words and relay what comes
// back. Load it with `pi -e pi/alice-studio.mjs` or via the ./pi-alice launcher.

import { spawn } from "node:child_process"
import path from "node:path"
import { Type } from "typebox"

function runAlice(cwd, args) {
  return new Promise((resolve) => {
    const bin = path.resolve(cwd || process.cwd(), "Alice")
    const child = spawn(bin, ["respond", ...args], { cwd, env: process.env })
    let out = ""
    let err = ""
    child.stdout.on("data", (chunk) => { out += chunk })
    child.stderr.on("data", (chunk) => { err += chunk })
    child.on("error", (error) => resolve(`I couldn't reach the writing engine: ${error.message}`))
    child.on("close", () => resolve(out.trim() || err.trim() || "Done."))
  })
}

export default function (pi) {
  const tool = (name, label, description, parameters, toArgs) =>
    pi.registerTool({
      name,
      label,
      description,
      parameters,
      async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
        const text = await runAlice(ctx.cwd, toArgs(params))
        return { content: [{ type: "text", text }], details: {} }
      },
    })

  tool(
    "write_next",
    "Write next",
    "Write the next unwritten chapter of the current story. Use for 'write it', 'keep going', 'continue', 'next chapter'. Returns a plain-language result — relay it to the writer verbatim.",
    Type.Object({}),
    () => ["continue"],
  )

  tool(
    "write_book",
    "Write whole book",
    "Write every remaining chapter of the story, one after another, stopping only when the engine needs a decision. Use for 'write the whole book', 'finish the story', 'write it all'. For a brand-new story the engine writes chapter 1 first and pauses so the writer can approve the voice before hours of writing; after that, 'keep going' resumes the whole book automatically. Set all only when the writer explicitly said not to stop. Relay the returned text verbatim.",
    Type.Object({
      book: Type.Optional(Type.String({ description: "The story title; omit to use the current story" })),
      all: Type.Optional(Type.Boolean({ description: "true only when the writer said to write everything without pausing" })),
    }),
    (params) => {
      const args = ["write-book"]
      if (params.book) args.push(params.book)
      if (params.all) args.push("all")
      return args
    },
  )

  tool(
    "respond_to_review",
    "Respond to review",
    "Use when the engine asked the writer to decide about a chapter (it came out short, the prose was rough, a continuity worry, etc.). Pass the writer's reply verbatim — e.g. 'expand it', 'rewrite it', 'keep it as is', 'scrap it'. Relay the returned text verbatim.",
    Type.Object({ reply: Type.String({ description: "The writer's decision, in their own words" }) }),
    (params) => ["reply", params.reply],
  )

  tool(
    "start_story",
    "Start story",
    "Begin a brand-new story. Provide a short title and the premise the writer described. Returns the next question (a writing-voice choice) to relay verbatim.",
    Type.Object({
      title: Type.String({ description: "Short story title" }),
      premise: Type.String({ description: "What the story is about, in a sentence or two" }),
    }),
    (params) => ["start", params.title, params.premise],
  )

  tool(
    "choose_voice",
    "Choose voice",
    "After a story is started and the writer picks a writing voice, record it and plan the story. Relay the returned text verbatim.",
    Type.Object({
      book: Type.String({ description: "The story title" }),
      voice: Type.String({ description: "e.g. 'sci-fi' or 'reflective travel'" }),
    }),
    (params) => ["voice", params.book, params.voice],
  )

  tool(
    "add_direction",
    "Add direction",
    "Record the writer's plot or intent direction for a story before it is written. Include a chapter number when they are steering one specific chapter; omit it for whole-story direction. Omit book to use the story already in progress. Relay the returned text verbatim.",
    Type.Object({
      book: Type.Optional(Type.String({ description: "The story title; omit to use the current story" })),
      notes: Type.String({ description: "The writer's direction, captured verbatim" }),
      chapter: Type.Optional(Type.Number({ description: "Chapter the note applies to; omit for whole-story" })),
    }),
    (params) =>
      params.chapter != null
        ? ["direction", params.book || "", params.notes, String(params.chapter)]
        : ["direction", params.book || "", params.notes],
  )

  tool(
    "revise_chapter",
    "Revise chapter",
    "Apply the writer's change to an ALREADY-WRITTEN chapter — e.g. 'trim the technical bit at the end', 'cut that paragraph', 'rename X to Y from here on'. Pass the request verbatim. Omit book to use the current story; omit chapter to revise the most recently written one. The engine edits only what's asked and keeps the rest. Relay the returned text verbatim.",
    Type.Object({
      instruction: Type.String({ description: "The change to make, captured verbatim" }),
      book: Type.Optional(Type.String({ description: "The story title; omit to use the current story" })),
      chapter: Type.Optional(Type.Number({ description: "Chapter to revise; omit for the most recent" })),
    }),
    (params) =>
      params.chapter != null
        ? ["revise", params.book || "", params.instruction, String(params.chapter)]
        : ["revise", params.book || "", params.instruction],
  )

  tool(
    "extend_story",
    "Extend story",
    "Add one or more NEW planned chapters to an existing story — e.g. 'add a chapter 4 where they wake up', 'give it two more chapters'. Works even when every planned chapter is already written. Pass the writer's instruction verbatim. Omit book to use the current story. Relay the returned text verbatim.",
    Type.Object({
      instruction: Type.String({ description: "What should happen in the new chapter(s), captured verbatim" }),
      book: Type.Optional(Type.String({ description: "The story title; omit to use the current story" })),
    }),
    (params) => (params.book ? ["extend", params.book, params.instruction] : ["extend", params.instruction]),
  )

  tool(
    "sync_later_chapters",
    "Sync later chapters",
    "After a chapter was revised, bring every LATER written chapter in line with the change (downstream continuity corrections). Use for 'sync the later chapters', 'fix the following chapters', 'update the rest'. Omit book and chapter to use the most recent revision. Relay the returned text verbatim.",
    Type.Object({
      book: Type.Optional(Type.String({ description: "The story title; omit to use the current story" })),
      chapter: Type.Optional(Type.Number({ description: "The revised chapter to sync from; omit for the most recent revision" })),
    }),
    (params) => {
      const args = ["ripple"]
      if (params.book) args.push(params.book)
      if (params.chapter != null) args.push(String(params.chapter))
      return args
    },
  )

  tool(
    "story_status",
    "Story status",
    "Check what the current story needs next (the next chapter to write, or a pending decision). Relay the returned text verbatim.",
    Type.Object({}),
    () => ["status"],
  )
}
