// The Rust root tested from TypeScript: `nsh test` runs this file in a headless runner built
// with the crate. The Rust flows are in tests/flows.rs.
import { expect, open, test } from "nsh/test";

test("opens on the library", async () => {
  const app = await open(".", { platform: "macos", width: 1280, height: 800 });
  await app.waitFor("All skills");
  expect(app.texts()).toContain("Link matrix");
});
