// The behaviour both fixture forms share. Like Angular, the form keeps a model fed only by the
// fields' `input` events; like a Material checkbox, the consent box toggles only on a trusted
// click that came with pointer and mouse presses, so a bare `.click()` does nothing. Done sends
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

// Save answers after a round trip, as the Console's does, then shows a snackbar of its own that
// stays: an earlier save's notice is still on screen when a later save is pressed.
let saves = 0;
document.querySelector('[debug-id="save-button"]').addEventListener("click", () => {
  saves += 1;
  const save = saves;
  setTimeout(() => {
    const notice = document.createElement("div");
    notice.setAttribute("role", "status");
    notice.dataset.save = String(save);
    notice.textContent = document.documentElement.lang.startsWith("pt") ? "Salvo" : "Saved";
    document.body.append(notice);
  }, 500);
});

// Done leaves for saved.html, carrying the model in the fragment.
document.querySelector('[debug-id="done-button"]').addEventListener("click", () => {
  const sent = new URLSearchParams({
    websiteUrl: model.websiteUrl,
    consent: String(model.consent),
    password: String(model.password.length),
    lang: document.documentElement.lang,
  });
  location.href = `saved.html#${sent}`;
});
