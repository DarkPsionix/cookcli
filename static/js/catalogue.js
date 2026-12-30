// Filtering the catalogue (`/recipes`) by category and by words. The cards are
// all in the page; on a server, its search also finds words inside the recipes,
// such as an ingredient. The filter stays in the URL (?q=…&category=…).
(function () {
    const grid = document.getElementById('recipes-grid');
    const field = document.getElementById('catalogue-field');
    const input = document.getElementById('catalogue-search');
    const chipBox = document.getElementById('catalogue-chips');
    const countLine = document.getElementById('catalogue-count');
    const none = document.getElementById('catalogue-none');
    if (!grid || !field || !input || !none) return;

    const cards = Array.from(grid.querySelectorAll('[data-type="recipe"]'));
    if (cards.length === 0) return;
    const chips = chipBox ? Array.from(chipBox.querySelectorAll('.chip')) : [];
    const labels = JSON.parse((countLine && countLine.dataset.labels) || '[]');

    // Case and accents aside, so "creme" finds "Crème".
    const fold = text => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
    const texts = new Map(cards.map(card => [card, fold(
        [card.dataset.name, card.dataset.tags, card.querySelector('.recipe-card-main').textContent].join(' ')
    )]));

    const params = new URLSearchParams(location.search);
    let category = params.get('category') || '';
    if (!chips.some(chip => chip.dataset.category === category)) category = '';
    input.value = params.get('q') || '';
    // The paths the server found for the words in the field.
    let found = new Set();
    let timer;
    let asked = 0;

    function apply() {
        const words = fold(input.value).split(/\s+/).filter(Boolean);
        let shown = 0;
        for (const card of cards) {
            const inCategory = !category || card.dataset.category === category;
            const matches = words.every(word => texts.get(card).includes(word)) || found.has(card.dataset.path);
            const show = inCategory && matches;
            card.classList.toggle('hidden', !show);
            if (show) shown++;
        }
        for (const chip of chips) {
            chip.setAttribute('aria-pressed', String(chip.dataset.category === category));
        }
        if (countLine && labels[shown] !== undefined) countLine.textContent = labels[shown];
        none.hidden = shown > 0;
    }

    function remember() {
        const url = new URL(location.href);
        for (const [name, value] of [['q', input.value.trim()], ['category', category]]) {
            if (value) url.searchParams.set(name, value);
            else url.searchParams.delete(name);
        }
        history.replaceState(history.state, '', url);
    }

    async function ask() {
        const query = input.value.trim();
        const id = ++asked;
        if (query.length < 2 || window.__STATIC_MODE__) return;
        try {
            const response = await fetch(`${window.__PREFIX__}/api/search?q=${encodeURIComponent(query)}`);
            if (!response.ok || id !== asked) return;
            const hits = await response.json();
            if (id !== asked) return;
            found = new Set(hits.map(hit => hit.path.replace(/\.(cook|menu)$/, '')));
            apply();
        } catch (error) {
            // The names and tags on the page still filter.
            console.error('Search failed:', error);
        }
    }

    input.addEventListener('input', () => {
        found = new Set();
        apply();
        remember();
        clearTimeout(timer);
        timer = setTimeout(ask, 250);
    });
    for (const chip of chips) {
        chip.addEventListener('click', () => {
            category = chip.dataset.category;
            apply();
            remember();
        });
    }

    field.hidden = false;
    if (chipBox) chipBox.hidden = false;
    apply();
    ask();
})();
