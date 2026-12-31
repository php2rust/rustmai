(function () {
    const STORAGE = 'kimai-resizable-columns:';
    const FIXED = 'kimai-rc-fixed';
    const MIN_WIDTH = 40;

    // the visible header cells of a list, and the key of its saved widths (null for a table without a name)
    function describe(table) {
        const box = table.closest('[class*="datatable_"]');
        const name = box === null ? undefined : (box.className.match(/(?:^|\s)datatable_(\S+)/) || [])[1];
        const cells = [...table.querySelectorAll(':scope > thead > tr > th[data-field]')]
            .filter((th) => th.offsetParent !== null);
        const key = name === undefined ? null : STORAGE + name + ':' + cells.map((th) => th.dataset.field).join(',');
        return {cells, key};
    }

    function read(key) {
        try {
            const widths = JSON.parse(localStorage.getItem(key));
            return Array.isArray(widths) ? widths : null;
        } catch (error) {
            return null;
        }
    }

    // widths in percent of the table width
    function apply(table, cells, widths) {
        cells.forEach((th, index) => { th.style.width = widths[index] + '%'; });
        table.classList.add(FIXED);
    }

    function freeze(table, cells) {
        const total = table.getBoundingClientRect().width;
        apply(table, cells, cells.map((th) => th.getBoundingClientRect().width / total * 100));
    }

    function reset(th) {
        const table = th.closest('table');
        const {key} = describe(table);
        if (key !== null) {
            localStorage.removeItem(key);
        }
        table.querySelectorAll(':scope > thead > tr > th').forEach((cell) => { cell.style.width = ''; });
        table.classList.remove(FIXED);
    }

    // moves the border between the column of the dragged handle and the next visible one
    function drag(event, th) {
        const table = th.closest('table');
        const {cells, key} = describe(table);
        const index = cells.indexOf(th);
        if (event.button !== 0 || index < 0 || index === cells.length - 1) {
            return;
        }
        event.preventDefault();
        if (!table.classList.contains(FIXED) || cells.some((cell) => cell.style.width === '')) {
            freeze(table, cells);
        }
        const handle = event.currentTarget;
        const total = table.getBoundingClientRect().width;
        const left = cells[index];
        const right = cells[index + 1];
        const leftWidth = left.getBoundingClientRect().width;
        const rightWidth = right.getBoundingClientRect().width;
        const start = event.clientX;
        const direction = getComputedStyle(table).direction === 'rtl' ? -1 : 1;
        const listeners = new AbortController();

        handle.setPointerCapture(event.pointerId);
        handle.classList.add('kimai-rc-active');
        document.body.classList.add('kimai-rc-dragging');
        handle.addEventListener('pointermove', (moveEvent) => {
            const delta = Math.max(MIN_WIDTH - leftWidth, Math.min(rightWidth - MIN_WIDTH, (moveEvent.clientX - start) * direction));
            left.style.width = (leftWidth + delta) / total * 100 + '%';
            right.style.width = (rightWidth - delta) / total * 100 + '%';
        }, {signal: listeners.signal});
        const stop = () => {
            listeners.abort();
            handle.classList.remove('kimai-rc-active');
            document.body.classList.remove('kimai-rc-dragging');
            if (key !== null) {
                localStorage.setItem(key, JSON.stringify(cells.map((cell) => parseFloat(cell.style.width))));
            }
        };
        handle.addEventListener('pointerup', stop, {signal: listeners.signal});
        handle.addEventListener('pointercancel', stop, {signal: listeners.signal});
    }

    function setup() {
        for (const table of document.querySelectorAll('table.dataTable')) {
            // a reloaded list is a new table; the old one went with its handles
            if (table.dataset.kimaiRc !== undefined) {
                continue;
            }
            table.dataset.kimaiRc = '';
            for (const th of table.querySelectorAll(':scope > thead > tr > th[data-field]')) {
                const handle = document.createElement('span');
                handle.className = 'kimai-rc-handle';
                handle.setAttribute('aria-hidden', 'true');
                handle.addEventListener('pointerdown', (event) => drag(event, th));
                // the click after a drag must not sort the column
                handle.addEventListener('click', (event) => event.stopPropagation());
                handle.addEventListener('dblclick', (event) => { event.stopPropagation(); reset(th); });
                th.appendChild(handle);
            }
            const {cells, key} = describe(table);
            const widths = key === null ? null : read(key);
            if (widths !== null && widths.length === cells.length) {
                apply(table, cells, widths);
            }
        }
    }

    document.addEventListener('kimai.initialized', setup);
    document.addEventListener('kimai.reloadedContent', setup);
})();
