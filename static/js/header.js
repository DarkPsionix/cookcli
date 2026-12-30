// The page header: the search field behind its button, and the menu behind the
// other one. Both close on Escape and on a click elsewhere.
(function () {
    const panel = document.getElementById('search-container');
    const toggle = document.getElementById('search-toggle');
    const input = document.getElementById('search-input');
    const menu = document.getElementById('more-dropdown');
    const menuToggle = document.getElementById('more-toggle');
    if (!panel || !toggle || !input || !menu || !menuToggle) return;

    function showSearch(open) {
        panel.hidden = !open;
        toggle.setAttribute('aria-expanded', String(open));
    }

    function showMenu(open) {
        menu.classList.toggle('hidden', !open);
        menuToggle.setAttribute('aria-expanded', String(open));
    }

    // Also for keyboard-shortcuts.js (`/`) and the search page, which keeps its
    // query on screen.
    window.CookHeader = {
        openSearch(focus = true) {
            showMenu(false);
            showSearch(true);
            if (focus) input.focus();
        },
    };

    toggle.addEventListener('click', () => {
        if (panel.hidden) window.CookHeader.openSearch();
        else showSearch(false);
    });

    menuToggle.addEventListener('click', () => showMenu(menu.classList.contains('hidden')));
    menu.addEventListener('click', event => {
        if (event.target.closest('button[type="button"]')) showMenu(false);
    });

    document.addEventListener('click', event => {
        if (!menu.parentElement.contains(event.target)) showMenu(false);
    });

    document.addEventListener('keydown', event => {
        if (event.key !== 'Escape') return;
        if (!menu.classList.contains('hidden')) {
            showMenu(false);
            menuToggle.focus();
        } else if (panel.contains(document.activeElement)) {
            showSearch(false);
            toggle.focus();
        }
    });
})();
