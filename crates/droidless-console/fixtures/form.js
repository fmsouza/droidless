// The behaviour both fixture forms share. Like Angular, the form keeps a model fed only by the
// fields' `input` events; like a Material checkbox, the consent box toggles only on a trusted
// click that came with pointer and mouse presses, so a bare `.click()` does nothing. Save sends
// the model to saved.html in its fragment, the password by its length only.
const model = { websiteUrl: "", password: "", consent: false };

for (const name of ["websiteUrl", "password"]) {
  const field = document.querySelector(`[formcontrolname="${name}"]`);
  field.addEventListener("input", () => { model[name] = field.value; });
}

const consent = document.querySelector('[formcontrolname="consent"]');
let pressed = { pointer: false, mouse: false };
consent.addEventListener("pointerdown", () => { pressed.pointer = true; });
consent.addEventListener("mousedown", () => { pressed.mouse = true; });
consent.addEventListener("click", (event) => {
  if (event.isTrusted && pressed.pointer && pressed.mouse) {
    model.consent = !model.consent;
    consent.setAttribute("aria-checked", String(model.consent));
  }
  pressed = { pointer: false, mouse: false };
});

document.querySelector('[debug-id="save-button"]').addEventListener("click", () => {
  const sent = new URLSearchParams({
    websiteUrl: model.websiteUrl,
    consent: String(model.consent),
    password: String(model.password.length),
    lang: document.documentElement.lang,
  });
  location.href = `saved.html#${sent}`;
});
