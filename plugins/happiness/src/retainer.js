(function () {
    var selector = function (name) { return '[data-happiness-retainer="' + name + '"]'; };
    var apply = function () {
        var toggle = document.querySelector(selector('enabled'));
        if (!toggle) {
            return;
        }
        var wrapper = document.getElementById('happiness-retainer-fields');
        var rows = [];
        if (!wrapper) {
            rows = ['hours', 'start'].map(function (name) {
                var input = document.querySelector(selector(name));
                return input ? input.closest('.mb-3') : null;
            }).filter(Boolean);
            if (rows.length === 2) {
                wrapper = document.createElement('div');
                wrapper.id = 'happiness-retainer-fields';
                wrapper.className = 'row';
                rows[0].parentNode.insertBefore(wrapper, rows[0]);
                rows.forEach(function (row) {
                    row.classList.add('col-md-6');
                    wrapper.appendChild(row);
                });
            }
        }
        var text = document.querySelector(selector('text'));
        var textRow = text ? text.closest('.mb-3') : null;
        (wrapper ? [wrapper] : rows).concat(textRow ? [textRow] : []).forEach(function (el) {
            el.classList.toggle('d-none', !toggle.checked);
        });
    };
    document.addEventListener('change', function (event) {
        if (event.target && event.target.matches && event.target.matches(selector('enabled'))) {
            apply();
        }
    });
    new MutationObserver(apply).observe(document.documentElement, {childList: true, subtree: true});
    apply();
})();
