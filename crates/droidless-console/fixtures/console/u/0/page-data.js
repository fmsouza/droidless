// The page data a Console page carries, as the Console's own pages carry it: a JSON string whose
// "1"."8" is the API key and "1"."27" the session id. The values are the fixture's own.
window.serializedInitialChunks = {
  startupData: JSON.stringify({ "1": { "1": "/console/u/0/developers/1111111111111111111", "8": "fixture-api-key", "27": "0a1b2c3d" } }),
};

// A file page holds no cookies, so the fixture stands in the sign-in cookie the Console page has.
Object.defineProperty(document, "cookie", {
  get() { return "OTHER=1; SAPISID=fixture-sapisid"; },
});
