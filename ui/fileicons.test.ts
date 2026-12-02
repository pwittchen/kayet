import { describe, expect, it } from "vitest";
import { fileIcons, iconFor } from "./fileicons";

describe("iconFor", () => {
  it("shows folders closed or open", () => {
    expect(iconFor("docs", true)).toBe("folder");
    expect(iconFor("docs", true, true)).toBe("folderOpen");
  });

  it("picks file icons by extension, case-insensitively", () => {
    expect(iconFor("README.md", false)).toBe("markdown");
    expect(iconFor("main.RS", false)).toBe("rust");
    expect(iconFor("app.tsx", false)).toBe("typescript");
    expect(iconFor("index.mjs", false)).toBe("javascript");
    expect(iconFor("tool.py", false)).toBe("python");
    expect(iconFor("main.go", false)).toBe("go");
    expect(iconFor("lib.hpp", false)).toBe("cpp");
    expect(iconFor("Gemfile", false)).toBe("ruby");
    expect(iconFor("index.html", false)).toBe("html");
    expect(iconFor("main.h", false)).toBe("c");
    expect(iconFor("data.xml", false)).toBe("code");
    expect(iconFor("package.json", false)).toBe("data");
    expect(iconFor("config.toml", false)).toBe("config");
    expect(iconFor("photo.JPG", false)).toBe("image");
    expect(iconFor("data.csv", false)).toBe("table");
    expect(iconFor("build.sh", false)).toBe("terminal");
  });

  it("lets well-known names win over the extension", () => {
    expect(iconFor("Cargo.lock", false)).toBe("lock");
    expect(iconFor("package-lock.json", false)).toBe("lock");
    expect(iconFor(".gitignore", false)).toBe("git");
    expect(iconFor(".env", false)).toBe("config");
    expect(iconFor(".env.local", false)).toBe("config");
    expect(iconFor("Dockerfile", false)).toBe("config");
  });

  it("draws language logos in the icon color", () => {
    expect(fileIcons.typescript).toContain('class="lang"');
    expect(fileIcons.typescript).toContain('fill="currentColor"');
    expect(fileIcons.typescript).not.toContain("style=");
  });

  it("falls back to a plain page", () => {
    expect(iconFor("notes", false)).toBe("file");
    expect(iconFor("archive.unknown", false)).toBe("file");
    expect(fileIcons[iconFor("x", false)]).toContain("<svg");
  });
});
