// The page data a Console page carries, as the Console's own pages carry it since 2026-12: the
// content of a `startupData` meta tag, a JSON string whose "1"."8" is the API key and "1"."27" the
// session id. The values are the fixture's own.
const startupData = document.createElement("meta");
startupData.className = "initialChunks";
startupData.setAttribute("itemprop", "startupData");
startupData.setAttribute(
  "content",
  JSON.stringify({ "1": { "1": "/console/u/0/developers/1111111111111111111", "8": "fixture-api-key", "27": "0a1b2c3d" } }),
);
document.head.appendChild(startupData);

// A file page holds no cookies, so the fixture stands in the sign-in cookie the Console page has.
Object.defineProperty(document, "cookie", {
  get() { return "OTHER=1; SAPISID=fixture-sapisid"; },
});
