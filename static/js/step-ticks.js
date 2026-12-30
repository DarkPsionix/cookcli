// Ticking the steps of a recipe as they are done: by the number, or by a click
// on the text. The ticks last as long as the tab, so changing the servings
// keeps them.
(function () {
    const root = document.getElementById('recipe-steps');
    const progress = document.getElementById('steps-progress');
    const bar = document.getElementById('steps-bar');
    if (!root || !progress || !bar) return;
    const buttons = Array.from(root.querySelectorAll('.step-number'));
    const key = 'recipe-steps-done:' + root.dataset.recipePath;

    let done = new Set();
    try {
        done = new Set(JSON.parse(sessionStorage.getItem(key) || '[]'));
    } catch (e) { /* storage disabled, or not ours: start afresh */ }

    function show() {
        let count = 0;
        buttons.forEach((button, index) => {
            const ticked = done.has(index);
            button.setAttribute('aria-pressed', String(ticked));
            if (ticked) count++;
        });
        progress.textContent = progress.dataset.label.replace('%1', count).replace('%2', buttons.length);
        bar.style.width = (100 * count / buttons.length) + '%';
    }

    function toggle(index) {
        if (!done.delete(index)) done.add(index);
        try {
            sessionStorage.setItem(key, JSON.stringify([...done]));
        } catch (e) { /* the ticks do not outlive the page */ }
        show();
    }

    buttons.forEach((button, index) => {
        button.addEventListener('click', () => toggle(index));
        button.closest('.step-box').querySelector('.step-body').addEventListener('click', event => {
            if (event.target.closest('a, button, [role="button"]')) return;
            if (!window.getSelection().isCollapsed) return;
            toggle(index);
        });
    });

    progress.hidden = false;
    show();
})();
