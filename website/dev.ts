// The dev server, with hot reload. `bun ./index.html …` alone would do, but it answers only
// /docs and /privacy, while the pages link to /docs/ and /privacy.html as the production server
// has them.
import { readdirSync } from "node:fs";
import home from "./index.html";
import privacy from "./privacy.html";
import docs from "./docs/index.html";
import settings from "./docs/settings/index.html";
import shortcuts from "./docs/shortcuts/index.html";

const alternatives: Record<string, typeof home> = {};
for (const file of readdirSync(new URL("./alternatives/", import.meta.url))) {
  alternatives[`/alternatives/${file}`] = (await import(`./alternatives/${file}`)).default;
}

const text = (name: string) => () => new Response(Bun.file(new URL(`./${name}`, import.meta.url)));

const server = Bun.serve({
  port: Number(process.env.PORT ?? 3000),
  development: true,
  routes: {
    "/": home,
    "/privacy.html": privacy,
    "/docs": docs,
    "/docs/": docs,
    "/docs/settings": settings,
    "/docs/settings/": settings,
    "/docs/shortcuts": shortcuts,
    "/docs/shortcuts/": shortcuts,
    ...alternatives,
    "/llms.txt": text("llms.txt"),
    "/llms-full.txt": text("llms-full.txt"),
  },
  fetch: () => new Response("Not found", { status: 404 }),
});

console.log(`kayet website (dev): ${server.url}`);
