// File tree: lazy directory loading, keyboard navigation, inline create/rename (incl. double-click), context menu,
// filtering by file type, git status colors.

import { api, basename, dirname, Entry, GitFileStatus, GitStatus, isWithin, join } from "./api";
import { confirmTrash } from "./dialog";
import { Dropdown, DropdownOption } from "./dropdown";
import { fileIcons, iconFor } from "./fileicons";
import { icons } from "./icons";

export interface TreeCallbacks {
  openFile: (path: string) => void;
  /** Called after an entry was renamed/moved, so an open document can follow it. */
  renamed: (from: string, to: string) => void;
  /** Called after an entry was moved to the Trash. */
  trashed: (path: string) => void;
  notify: (message: string) => void;
}

type Editing =
  | { kind: "new-file" | "new-folder"; dir: string }
  | { kind: "rename"; path: string };

interface Row {
  entry: Entry;
  depth: number;
}

/** The file type of a file name: its extension, lower-cased (`""` for none or a bare dotfile). */
export function fileType(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : "";
}

/** The file types among `files` with how many files have each, ordered by name. */
export function fileTypes(files: string[]): [type: string, count: number][] {
  const counts = new Map<string, number>();
  for (const file of files) {
    const type = fileType(basename(file));
    if (type) counts.set(type, (counts.get(type) ?? 0) + 1);
  }
  return [...counts].sort(([a], [b]) => a.localeCompare(b));
}

/** Whether two git statuses are the same (so an unchanged one doesn't re-render the tree). */
function sameStatus(a: GitStatus | null, b: GitStatus | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The file type icon of a row (hidden with the file icons setting off, see theme.css). */
function fileIcon(name: string, isDir: boolean, expanded: boolean): HTMLElement {
  const icon = document.createElement("span");
  icon.className = "icon";
  icon.innerHTML = fileIcons[iconFor(name, isDir, expanded)];
  return icon;
}

export class FileTree {
  private root = "";
  private readonly children = new Map<string, Entry[]>();
  private readonly expanded = new Set<string>();
  private rows: Row[] = [];
  private selected: string | null = null;
  private active: string | null = null;
  private editing: Editing | null = null;
  private menuTarget: Entry | null = null;
  /** The file types shown (none: all files), and the folders holding files of those types. */
  private filter = new Set<string>();
  private filterDirs = new Set<string>();
  /** Git status of the workspace (null: not in a repository); loads after the tree renders. */
  private git: GitStatus | null = null;
  private gitLoading = false;
  private gitPending = false;
  /** Picking a type toggles it (the list stays open); All Files (`""`) clears the filter. */
  private readonly filterMenu = new Dropdown(
    [["", "All Files"]],
    (type) => void this.setFilter(type ? this.toggled(type) : []),
    {
      load: () => this.typeOptions(),
      checked: (type) => (type ? this.filter.has(type) : this.filter.size === 0),
      keepOpen: (type) => type !== "",
    },
  );

  constructor(
    private readonly el: HTMLElement,
    private readonly cb: TreeCallbacks,
  ) {
    this.filterMenu.el.className = "tree-filter";
    el.addEventListener("keydown", (e) => this.onKeyDown(e));
    el.addEventListener("contextmenu", (e) => this.onContextMenu(e));
    el.addEventListener("dblclick", (e) => this.onDoubleClick(e));
  }

  async setRoot(root: string): Promise<void> {
    this.root = root;
    this.children.clear();
    this.expanded.clear();
    this.selected = null;
    this.editing = null;
    this.filter = new Set();
    this.filterDirs.clear();
    this.git = null;
    await this.load(root);
    this.render();
    void this.loadGit();
  }

  setActive(path: string | null): void {
    this.active = path;
    if (path) {
      // Reveal the active file by expanding its ancestors (loaded lazily).
      void this.revealPath(path);
    } else {
      this.render();
    }
  }

  /** Re-lists every loaded directory (called on file system changes). */
  async refresh(): Promise<void> {
    if (!this.root) return;
    const dirs = [...this.children.keys()];
    await Promise.all([
      this.filter.size ? this.loadFilterDirs() : null,
      ...dirs.map(async (dir) => {
        try {
          this.children.set(dir, await api.listDir(dir));
        } catch {
          this.children.delete(dir);
          this.expanded.delete(dir);
        }
      }),
    ]);
    this.render();
    void this.loadGit();
  }

  /** Reloads the git status and re-renders; a request made while one runs is run after it. */
  private async loadGit(): Promise<void> {
    if (this.gitLoading) {
      this.gitPending = true;
      return;
    }
    this.gitLoading = true;
    const root = this.root;
    try {
      const git = await api.gitStatus().catch(() => null);
      if (root === this.root && !sameStatus(git, this.git)) {
        this.git = git;
        this.render();
      }
    } finally {
      this.gitLoading = false;
      if (this.gitPending) {
        this.gitPending = false;
        void this.loadGit();
      }
    }
  }

  /** Header note that the workspace is in a git repository: a branch icon and the branch. */
  private gitBadge(git: GitStatus): HTMLElement {
    const badge = document.createElement("span");
    badge.className = "tree-git";
    const branch = git.branch ?? "detached";
    badge.title = git.branch ? `Git repository · branch ${git.branch}` : "Git repository · detached HEAD";
    badge.setAttribute("aria-label", badge.title);
    const name = document.createElement("span");
    name.textContent = branch;
    badge.innerHTML = fileIcons.git;
    badge.append(name);
    return badge;
  }

  /** The git status of an entry: its own, or that of an untracked / ignored folder holding it. */
  private gitStatus(path: string): GitFileStatus | undefined {
    const git = this.git;
    if (!git) return undefined;
    const own = git.paths[path];
    if (own) return own;
    for (let d = dirname(path); isWithin(this.root, d); d = dirname(d)) {
      const tree = git.trees[d];
      if (tree) return tree;
      if (d === this.root) break;
    }
    return undefined;
  }

  /** The file types the tree is filtered by, in order (empty: none). */
  get fileFilter(): string[] {
    return [...this.filter].sort();
  }

  /** Shows only files of `types` and the folders holding them; no types show everything again. */
  async setFilter(types: string[]): Promise<void> {
    this.filter = new Set(types);
    if (types.length) await this.loadFilterDirs();
    else this.filterDirs.clear();
    this.render();
  }

  /** The filter with `type` added, or removed if it was in it. */
  private toggled(type: string): string[] {
    const types = new Set(this.filter);
    if (!types.delete(type)) types.add(type);
    return [...types];
  }

  private async workspaceFiles(): Promise<string[]> {
    try {
      return await api.listFiles();
    } catch (e) {
      this.cb.notify(String(e));
      return [];
    }
  }

  /** The folders (recursively) holding files of the filtered types, from the workspace file list. */
  private async loadFilterDirs(): Promise<void> {
    const types = this.filter;
    const dirs = new Set<string>();
    for (const file of await this.workspaceFiles()) {
      if (!types.has(fileType(basename(file)))) continue;
      for (let d = dirname(file); d !== this.root && isWithin(this.root, d) && !dirs.has(d); d = dirname(d)) {
        dirs.add(d);
      }
    }
    // A filter changed meanwhile loads its own folders.
    if (types === this.filter) this.filterDirs = dirs;
  }

  private async typeOptions(): Promise<DropdownOption[]> {
    const types = fileTypes(await this.workspaceFiles());
    return [["", "All Files"], ...types.map(([type, count]): DropdownOption => [type, `.${type}`, String(count)])];
  }

  /** Whether an entry is shown under the current filter. */
  private passes(entry: Entry): boolean {
    if (!this.filter.size) return true;
    return entry.is_dir ? this.filterDirs.has(entry.path) : this.filter.has(fileType(entry.name));
  }

  focus(): void {
    this.el.focus();
  }

  private async load(dir: string): Promise<void> {
    try {
      this.children.set(dir, await api.listDir(dir));
    } catch (e) {
      this.children.set(dir, []);
      if (dir === this.root) this.cb.notify(String(e));
    }
  }

  private async revealPath(path: string): Promise<void> {
    if (!isWithin(this.root, path)) return this.render();
    const ancestors: string[] = [];
    for (let d = dirname(path); d !== this.root && isWithin(this.root, d); d = dirname(d)) {
      ancestors.unshift(d);
    }
    for (const dir of ancestors) {
      this.expanded.add(dir);
      if (!this.children.has(dir)) await this.load(dir);
    }
    this.selected = path;
    this.render();
    this.el.querySelector(".tree-row.active")?.scrollIntoView({ block: "nearest" });
  }

  private async toggle(dir: string, open?: boolean): Promise<void> {
    const willOpen = open ?? !this.expanded.has(dir);
    if (willOpen) {
      this.expanded.add(dir);
      if (!this.children.has(dir)) await this.load(dir);
    } else {
      this.expanded.delete(dir);
    }
    this.render();
  }

  // ---- rendering ----

  private render(): void {
    const frag = document.createDocumentFragment();
    const header = document.createElement("div");
    header.className = "tree-header";
    const title = document.createElement("span");
    title.className = "tree-title";
    title.textContent = basename(this.root) || this.root;
    title.title = this.root;
    const types = this.fileFilter.map((type) => `.${type}`).join(", ");
    const button = this.filterMenu.el;
    if (types) button.textContent = types;
    else button.innerHTML = icons.filter;
    button.classList.toggle("on", types !== "");
    button.title = types ? `Showing ${types} files` : "Filter by File Type";
    header.append(title);
    if (this.git) header.append(this.gitBadge(this.git));
    header.append(button);
    if (types) {
      const clear = document.createElement("button");
      clear.type = "button";
      clear.className = "tree-filter-clear";
      clear.title = "Clear Filter";
      clear.setAttribute("aria-label", "Clear Filter");
      clear.innerHTML = icons.close;
      clear.addEventListener("click", () => void this.setFilter([]));
      header.append(clear);
    }
    frag.append(header);

    this.rows = [];
    const list = document.createElement("div");
    list.className = "tree-list";
    list.setAttribute("role", "tree");
    this.renderDir(this.root, 0, list);
    if (types && !this.rows.length) {
      const empty = document.createElement("div");
      empty.className = "tree-empty";
      empty.textContent = `No ${types} files`;
      list.append(empty);
    }
    frag.append(list);

    const filterFocused = document.activeElement === this.filterMenu.el;
    this.el.replaceChildren(frag);
    if (filterFocused) this.filterMenu.el.focus();
    const input = this.el.querySelector<HTMLInputElement>("input.tree-input");
    if (input) {
      input.focus();
      const dot = input.value.lastIndexOf(".");
      input.setSelectionRange(0, dot > 0 && this.editing?.kind === "rename" ? dot : input.value.length);
    }
  }

  private renderDir(dir: string, depth: number, into: HTMLElement): void {
    if (this.editing && this.editing.kind !== "rename" && this.editing.dir === dir) {
      into.append(this.inputRow(depth, "", this.editing.kind === "new-folder"));
    }
    for (const entry of this.children.get(dir) ?? []) {
      const renaming = this.editing?.kind === "rename" && this.editing.path === entry.path;
      if (!renaming && !this.passes(entry)) continue;
      if (renaming) {
        into.append(this.inputRow(depth, entry.name, entry.is_dir));
      } else {
        into.append(this.row(entry, depth));
      }
      this.rows.push({ entry, depth });
      if (entry.is_dir && this.expanded.has(entry.path)) {
        this.renderDir(entry.path, depth + 1, into);
      }
    }
  }

  private row(entry: Entry, depth: number): HTMLElement {
    const row = document.createElement("div");
    row.className = "tree-row";
    row.setAttribute("role", "treeitem");
    row.dataset.path = entry.path;
    row.style.setProperty("--depth", String(depth));
    if (entry.is_dir) {
      row.classList.add("dir");
      row.setAttribute("aria-expanded", String(this.expanded.has(entry.path)));
    }
    if (entry.path === this.active) row.classList.add("active");
    if (entry.path === this.selected) row.classList.add("selected");
    const status = this.gitStatus(entry.path);
    if (status) row.classList.add(`git-${status}`);

    const chevron = document.createElement("span");
    chevron.className = "chevron";
    if (entry.is_dir) chevron.innerHTML = icons.chevron;
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = entry.name;
    row.append(chevron, fileIcon(entry.name, entry.is_dir, this.expanded.has(entry.path)), name);

    if (!entry.is_dir) {
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "remove";
      remove.title = "Move to Trash";
      remove.setAttribute("aria-label", `Move ${entry.name} to Trash`);
      remove.innerHTML = icons.close;
      remove.addEventListener("click", (e) => {
        e.stopPropagation();
        void this.confirmAndTrash(entry);
      });
      row.append(remove);
    }

    row.addEventListener("click", (e) => {
      this.selected = entry.path;
      if (entry.is_dir) void this.toggle(entry.path);
      else if (e.detail < 2) {
        // Only the first click opens the file; a second one is part of a rename double-click.
        this.cb.openFile(entry.path);
        this.render();
      }
    });
    return row;
  }

  private inputRow(depth: number, value: string, isDir: boolean): HTMLElement {
    const row = document.createElement("div");
    row.className = "tree-row editing" + (isDir ? " dir" : "");
    row.style.setProperty("--depth", String(depth));
    const chevron = document.createElement("span");
    chevron.className = "chevron";
    const icon = fileIcon(value, isDir, false);
    const input = document.createElement("input");
    input.className = "tree-input";
    input.value = value;
    input.spellcheck = false;
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") void this.commitEdit(input.value);
      else if (e.key === "Escape") this.cancelEdit();
    });
    input.addEventListener("blur", () => {
      if (this.editing) void this.commitEdit(input.value);
    });
    row.append(chevron, icon, input);
    return row;
  }

  // ---- create / rename / trash ----

  private startEdit(editing: Editing): void {
    this.editing = editing;
    if (editing.kind !== "rename" && editing.dir !== this.root) {
      void this.toggle(editing.dir, true);
    } else {
      this.render();
    }
  }

  private cancelEdit(): void {
    this.editing = null;
    this.render();
    this.el.focus();
  }

  private async commitEdit(raw: string): Promise<void> {
    const editing = this.editing;
    if (!editing) return;
    this.editing = null;
    const name = raw.trim();
    if (!name || name.includes("/")) {
      if (name.includes("/")) this.cb.notify("Names cannot contain “/”.");
      this.render();
      return;
    }
    try {
      if (editing.kind === "rename") {
        if (name !== basename(editing.path)) {
          const to = await api.rename(editing.path, join(dirname(editing.path), name));
          this.cb.renamed(editing.path, to);
          this.selected = to;
        }
      } else if (editing.kind === "new-folder") {
        const path = await api.createDir(join(editing.dir, name));
        this.selected = path;
      } else {
        const path = await api.createFile(join(editing.dir, name));
        this.selected = path;
        this.cb.openFile(path);
      }
    } catch (e) {
      this.cb.notify(String(e));
    }
    await this.refresh();
    this.el.focus();
  }

  /** Double-clicking a file name starts an inline rename. */
  private onDoubleClick(e: MouseEvent): void {
    if (this.editing) return;
    // Rows are re-rendered on click, so resolve the row under the pointer rather than e.target.
    const nameEl = document.elementFromPoint(e.clientX, e.clientY)?.closest(".tree-row:not(.dir) .name");
    const path = nameEl?.closest<HTMLElement>(".tree-row")?.dataset.path;
    if (!path) return;
    e.preventDefault();
    this.selected = path;
    this.startEdit({ kind: "rename", path });
  }

  private async trash(entry: Entry): Promise<void> {
    try {
      await api.trash(entry.path);
      this.cb.trashed(entry.path);
    } catch (e) {
      this.cb.notify(String(e));
    }
    await this.refresh();
  }

  private async confirmAndTrash(entry: Entry): Promise<void> {
    if (await confirmTrash(entry.name)) await this.trash(entry);
  }

  // ---- context menu ----

  private onContextMenu(e: MouseEvent): void {
    e.preventDefault();
    const rowEl = (e.target as HTMLElement).closest<HTMLElement>(".tree-row");
    const path = rowEl?.dataset.path;
    const entry = path ? this.rows.find((r) => r.entry.path === path)?.entry ?? null : null;
    this.menuTarget = entry;
    if (entry) {
      this.selected = entry.path;
      this.render();
    }
    const items = [
      { id: "ctx:new-file", label: "New File" },
      { id: "ctx:new-folder", label: "New Folder" },
    ];
    const entryItems = entry
      ? [
          { id: null },
          { id: "ctx:rename", label: "Rename" },
          { id: "ctx:reveal", label: "Reveal in Finder" },
          { id: null },
          { id: "ctx:trash", label: "Move to Trash" },
        ]
      : [{ id: null }, { id: "ctx:reveal", label: "Reveal in Finder" }];
    void api.showContextMenu([...items, ...entryItems]);
  }

  /** Handles a `ctx:*` menu event; returns true if it was ours. */
  handleMenu(id: string): boolean {
    if (!id.startsWith("ctx:")) return false;
    const target = this.menuTarget;
    const targetDir = !target ? this.root : target.is_dir ? target.path : dirname(target.path);
    switch (id) {
      case "ctx:new-file":
        this.startEdit({ kind: "new-file", dir: targetDir });
        break;
      case "ctx:new-folder":
        this.startEdit({ kind: "new-folder", dir: targetDir });
        break;
      case "ctx:rename":
        if (target) this.startEdit({ kind: "rename", path: target.path });
        break;
      case "ctx:reveal":
        void api.reveal(target?.path ?? this.root).catch((e) => this.cb.notify(String(e)));
        break;
      case "ctx:trash":
        if (target) void this.trash(target);
        break;
    }
    return true;
  }

  // ---- keyboard ----

  private onKeyDown(e: KeyboardEvent): void {
    // Keys on the header's controls (the filter) are theirs.
    if (this.editing || e.target !== this.el) return;
    const index = this.rows.findIndex((r) => r.entry.path === this.selected);
    const current = index >= 0 ? this.rows[index] : null;
    const select = (i: number) => {
      const row = this.rows[Math.max(0, Math.min(this.rows.length - 1, i))];
      if (!row) return;
      this.selected = row.entry.path;
      this.render();
      this.el.querySelector(".tree-row.selected")?.scrollIntoView({ block: "nearest" });
    };

    switch (e.key) {
      case "ArrowDown":
        select(index + 1);
        break;
      case "ArrowUp":
        select(index < 0 ? this.rows.length - 1 : index - 1);
        break;
      case "ArrowRight":
        if (current?.entry.is_dir) {
          if (!this.expanded.has(current.entry.path)) void this.toggle(current.entry.path, true);
          else select(index + 1);
        }
        break;
      case "ArrowLeft":
        if (current?.entry.is_dir && this.expanded.has(current.entry.path)) {
          void this.toggle(current.entry.path, false);
        } else if (current) {
          const parent = this.rows.findIndex((r) => r.entry.path === dirname(current.entry.path));
          if (parent >= 0) select(parent);
        }
        break;
      case "Enter":
        if (current?.entry.is_dir) void this.toggle(current.entry.path);
        else if (current) this.cb.openFile(current.entry.path);
        break;
      case "Escape":
        if (this.filter.size) void this.setFilter([]);
        else return;
        break;
      case "Backspace":
        if (e.metaKey && current) void this.trash(current.entry);
        else return;
        break;
      default:
        return;
    }
    e.preventDefault();
  }
}
