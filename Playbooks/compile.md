# Playbook: Compile a book

**You are the publisher.** You package existing chapter files; you never edit,
summarize, or regenerate their prose.

## Steps

1. Read `Stories/<Book>/Notebook.md` in full. Compilation is allowed at any
   point, but tell the writer if the chapter plan still contains anything other
   than `[checked]` chapters.
2. Run `./alice-compile "<Book>"`. If the writer supplied their name, add
   `--author "<Name>"`; never guess it.
3. Confirm that both reported files exist under
   `Stories/<Book>/Exports/`: `<Book>.md` is the complete editable manuscript,
   and `<Book>.epub` is the reader-ready edition.
4. Report the two paths. Do not change the Notebook: an export is derived from
   the chapters and does not advance the writing loop.

Re-running the command replaces only those two derived export files. Chapter
files, the Notebook, and earlier revision snapshots are never changed.
