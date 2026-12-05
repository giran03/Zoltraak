import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { discordOutline } from "../src/lib/settingsOutlines.ts";

// Section ids are derived from titles, so renaming a section silently drops it from the outline.
test("each Discord outline entry matches a section title", () => {
  const source = ["DiscordSettings", "DiscordBotSettings", "DiscordSenderSettings"]
    .map(name => readFileSync(new URL(`../src/components/${name}.tsx`, import.meta.url), "utf8")).join("\n");
  const titles = [...source.matchAll(/(?:title=|global: |application: |server: )"([^"]+)"/g)].map(match => match[1]!);
  const ids = new Set(titles.map(title => `section-${title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "")}`));
  for (const item of discordOutline(true)) assert.ok(ids.has(item.id), `no section for ${item.id}`);
});

test("bot sections are only outlined in bot mode", () => {
  const webhook = discordOutline(false).map(item => item.id);
  assert.ok(!webhook.includes("section-bot-profile"));
  assert.ok(discordOutline(true).some(item => item.id === "section-bot-profile"));
});
