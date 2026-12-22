const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
const extension = document.getElementById('extension');

function selectFormat(index, moveFocus = false) {
  const selected = tabs[index];
  if (!selected || !extension) return;

  tabs.forEach((tab) => {
    const active = tab === selected;
    tab.setAttribute('aria-selected', String(active));
    tab.tabIndex = active ? 0 : -1;
    const panel = document.getElementById(tab.getAttribute('aria-controls'));
    if (panel) panel.hidden = !active;
  });
  extension.textContent = `.${selected.dataset.format}`;
  if (moveFocus) selected.focus();
}

tabs.forEach((tab, index) => {
  tab.addEventListener('click', () => selectFormat(index));
  tab.addEventListener('keydown', (event) => {
    let next;
    switch (event.key) {
      case 'ArrowRight': next = (index + 1) % tabs.length; break;
      case 'ArrowLeft': next = (index - 1 + tabs.length) % tabs.length; break;
      case 'Home': next = 0; break;
      case 'End': next = tabs.length - 1; break;
      default: return;
    }
    event.preventDefault();
    selectFormat(next, true);
  });
});
