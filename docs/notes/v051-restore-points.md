# T4.4: restore points

## Where it lives
`crates/review/src/restore.rs` with `restore/files.rs` (what is recorded of a file, and writing it back) and `restore/point.rs` (the file of a point, and the end of old ones). The operations `restore.record`, `list`, `changes`, `read` and `restore` go through the same `vim.rvim.review` as those of the comments. `runtime/lua/vim/rvim/restore.lua` is the public API. It always uses a thread: recording waits for the disk and for Git.

`$XDG_STATE_HOME/rvim/restore/<name>-<hash of the root>/`, 0700:
- `git-sha1/`: a Git folder with the objects, in the hash format of the project.
- `<milliseconds>.point`, 0600: the tree, the commit that was checked out, the label, the permissions other than 0644 and 0755, and what was left out. Written beside and renamed, so a point is there completely or not at all.
- `lock`, and `tmp-*` for a temporary index. What a killed process leaves of these is removed by the next one.

## Recording
1. The user's Git lists the files: tracked ones, and untracked ones that are not ignored.
2. The user's index is copied with its time. Git compares this time with those of the files to find changes in the same moment; with a newer time it would miss them.
3. `git update-index` with the own Git folder and the copied index reads the files that changed. `info/attributes` there switches off filters and line end conversions, so the bytes of the files are recorded. A tracked file that Git would convert is always read, because the index knows the converted content only.
4. `git write-tree --missing-ok`. Unchanged content is not copied: its objects are in the repository. They are visible to the own Git folder for reading only, since Git changes the time of an object that it would write again.

An index that this cannot use (split, sparse, none yet) is replaced by an empty one. Then all files are read. (Git itself sets the time of the shared part of a split index at every read. Nothing else in the repository changes.)

## Restoring
The project is recorded first; that point undoes the restore. Then only the files that differ are touched: `.gitignore` first, then removals, then the rest. A file is written beside its place and renamed, so a full disk leaves the old one.

A file is skipped, with a reason, if
- a buffer has changes for it that are not saved,
- it was not recorded, at the point or just now: it would be lost,
- it changed since it was recorded just now,
- one of its folders is a symbolic link or a file,
- the rules of that time ignore it, or
- its content was only in the user's repository and is gone from there.

Whether an agent is working is for the caller to ask.

## Removal
With every `record` and `list`, for all projects: points older than 14 days, and objects older than the oldest point that stays. Only files with the names that this module gives. An editor in which nobody uses the restore points removes nothing.

## Tests
The tests of the crate (kinds of files and repositories, races, removal) and `tests/rvim_restore_verify.py` (buffers, input during a slow recording, a killed editor, a full disk).
