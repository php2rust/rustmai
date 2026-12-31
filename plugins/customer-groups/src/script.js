(function () {
    const TIMESHEETS_URL = __CUSTOMER_GROUPS_TIMESHEETS_URL__;
    const SUFFIX = '-ts-dropdown';
    const states = new WeakMap();

    // TomSelect gives its list the id "<select id>-ts-dropdown" and stores itself on the select
    function getTomSelect(content) {
        if (!content.id.endsWith(SUFFIX)) {
            return null;
        }
        const select = document.getElementById(content.id.slice(0, -SUFFIX.length));

        return select !== null && select.tomselect !== undefined ? select.tomselect : null;
    }

    function isProjectSelect(tomselect) {
        return /(^|_)projects?$/.test(tomselect.inputId);
    }

    // "open": customers opened by the user; "searchClosed": customers closed while searching
    function getState(tomselect) {
        let state = states.get(tomselect);
        if (state === undefined) {
            state = {open: new Set(), searchClosed: new Set(), query: ''};
            states.set(tomselect, state);
            // every time the list opens, all customers start closed
            tomselect.on('dropdown_close', function () {
                state.open.clear();
                state.searchClosed.clear();
            });
        }

        return state;
    }

    function isShown(content, option) {
        return content.contains(option) && option.closest('.kcg-closed') === null;
    }

    // counts the customers of all the projects in the list, not only of the ones matching the search
    function countGroups(tomselect) {
        const field = tomselect.settings.optgroupField;
        const groups = new Set();
        for (const option of Object.values(tomselect.options)) {
            if (option[field] !== undefined) {
                groups.add(option[field]);
            }
        }

        return groups.size;
    }

    function applyGroups(content, tomselect) {
        const state = getState(tomselect);
        const query = tomselect.inputValue();
        if (query !== state.query) {
            state.query = query;
            state.searchClosed.clear();
        }

        // the projects of one customer (e.g. the form has a customer selected) need no tree and no header
        const single = countGroups(tomselect) < 2;
        content.parentElement.classList.toggle('kcg-projects', !single);
        content.parentElement.classList.toggle('kcg-single', single);

        for (const group of content.querySelectorAll(':scope > .optgroup')) {
            const header = group.querySelector(':scope > .optgroup-header');
            if (header === null) {
                continue;
            }
            const label = header.textContent;
            const open = single || (query !== '' ? !state.searchClosed.has(label) : state.open.has(label));
            const options = group.querySelectorAll(':scope > .option');
            header.classList.add('kcg-header');
            header.dataset.count = options.length;
            group.classList.toggle('kcg-closed', !open);
            // hidden projects must not be reachable with the arrow keys or Enter
            for (const option of options) {
                if (open && option.dataset.kcgHidden !== undefined) {
                    option.setAttribute('data-selectable', '');
                    delete option.dataset.kcgHidden;
                } else if (!open && option.hasAttribute('data-selectable')) {
                    option.removeAttribute('data-selectable');
                    option.dataset.kcgHidden = '';
                }
            }
        }

        // TomSelect highlights an option before this runs: never leave the highlight on a hidden project
        const active = tomselect.activeOption;
        if (active === null || !isShown(content, active)) {
            const first = query !== '' ? content.querySelector('[data-selectable]') : null;
            if (first !== null) {
                tomselect.setActiveOption(first);
            } else if (active !== null) {
                tomselect.clearActiveOption();
            }
        }
    }

    // let the list reach the bottom of the window (at least TomSelect's 200px)
    function fitHeight(dropdown) {
        const content = dropdown.querySelector('.ts-dropdown-content');
        if (content === null || dropdown.style.display === 'none') {
            return;
        }
        const height = Math.max(200, Math.floor(window.innerHeight - content.getBoundingClientRect().top - 12)) + 'px';
        if (content.style.maxHeight !== height) {
            content.style.maxHeight = height;
        }
    }

    function toggleGroup(event) {
        const header = event.target instanceof Element ? event.target.closest('.kcg-header') : null;
        if (header === null) {
            return;
        }
        // keep the focus in the select (TomSelect closes the list on blur) and stop TomSelect's handlers
        event.preventDefault();
        event.stopPropagation();
        const content = header.closest('.ts-dropdown-content');
        const tomselect = content !== null ? getTomSelect(content) : null;
        if (tomselect === null) {
            return;
        }
        const state = getState(tomselect);
        const set = tomselect.inputValue() !== '' ? state.searchClosed : state.open;
        const label = header.textContent;
        if (set.has(label)) {
            set.delete(label);
        } else {
            set.add(label);
        }
        applyGroups(content, tomselect);

        // scroll the opened projects into view, without pushing the customer out of the top
        const group = header.parentElement;
        if (!group.classList.contains('kcg-closed')) {
            const box = content.getBoundingClientRect();
            const rect = group.getBoundingClientRect();
            const overflow = rect.bottom - box.bottom;
            if (overflow > 0) {
                content.scrollTop += Math.min(overflow, rect.top - box.top);
            }
        }
    }

    // touch screens: TomSelect puts the cursor in its search box at once, and the phone's keyboard then covers
    // half of the list. With a finger, a tap opens the list without the keyboard (inputmode "none"); a tap on
    // the select while its list is open brings the keyboard up to type a search. Mouse and pen are untouched.
    function touchWithoutKeyboard() {
        let typing = null;
        document.addEventListener('pointerdown', function (event) {
            if (event.pointerType !== 'touch' || !(event.target instanceof Element)) {
                return;
            }
            const wrapper = event.target.closest('.ts-wrapper');
            const input = wrapper !== null ? wrapper.querySelector('.ts-control input') : null;
            if (input === null) {
                return;
            }
            if (!wrapper.classList.contains('dropdown-active')) {
                input.inputMode = 'none';
            } else if (document.activeElement === input && input.inputMode === 'none') {
                typing = input;
            }
        }, true);
        // the keyboard only shows when the box gets the focus: take it away and give it back, during the tap
        document.addEventListener('click', function () {
            if (typing === null) {
                return;
            }
            const input = typing;
            typing = null;
            input.blur();
            input.inputMode = 'text';
            input.focus();
        }, true);
    }

    // Kimai's API client, with the session of the page
    let api = null;
    document.addEventListener('kimai.initialized', function (event) {
        try {
            api = event.detail.kimai.getPlugin('api');
        } catch (error) {
            console.warn('CustomerGroupsBundle: no API client, no default project', error);
        }
    });

    // runs "callback" once the select that "select" reloads (e.g. the activities of a project) is not loading:
    // Kimai ignores a new change while that list is still loading
    function whenRelatedIdle(select, callback) {
        const related = select.dataset.relatedSelect ? document.getElementById(select.dataset.relatedSelect) : null;
        if (related === null || related.dataset.reloading !== '1') {
            callback();
            return;
        }
        // "data-reloaded" fires before Kimai marks the list as loaded
        related.addEventListener('data-reloaded', function () { setTimeout(callback, 0); }, {once: true});
    }

    // Timesheet forms: when a customer is chosen, Kimai loads its projects and selects one only if it is the
    // only one. Otherwise select the project of the user's latest entry for that customer, if it is in the list.
    // A project chosen in the meantime, or another customer, wins.
    function defaultProject() {
        // "data-reloaded" does not bubble: listen while it goes down to the select
        document.addEventListener('data-reloaded', function (event) {
            const project = event.target;
            if (!(project instanceof HTMLSelectElement) || project.multiple || project.id === '') {
                return;
            }
            const customer = document.querySelector('select[data-related-select="' + CSS.escape(project.id) + '"]');
            if (customer === null || customer.multiple || !/^timesheet_\w*\[customer\]$/.test(customer.name) || customer.value === '') {
                return;
            }
            const values = [...project.options].map(option => option.value).filter(value => value !== '');
            const customerId = customer.value;
            const pick = function (value) {
                if (customer.value !== customerId || project.value !== '' || !values.includes(value)) {
                    return;
                }
                whenRelatedIdle(project, function () {
                    if (customer.value !== customerId || project.value !== '') {
                        return;
                    }
                    if (project.tomselect !== undefined) {
                        // also triggers "change", so that Kimai loads the activities of the project
                        project.tomselect.setValue(value);
                    } else {
                        project.value = value;
                        project.dispatchEvent(new Event('change', {bubbles: true}));
                    }
                });
            };
            // Kimai sets the value before this event and triggers "change" after it: decide afterwards
            setTimeout(function () {
                if (project.value !== '' || values.length === 0) {
                    return;
                }
                if (values.length === 1) {
                    pick(values[0]);
                    return;
                }
                if (api === null) {
                    return;
                }
                const query = {'customers[]': customerId, size: 1, orderBy: 'begin', order: 'DESC'};
                api.get(TIMESHEETS_URL, query, function (timesheets) {
                    const latest = Array.isArray(timesheets) && timesheets.length > 0 ? timesheets[0] : null;
                    const id = latest !== null ? latest.project : null;
                    if (id !== null && id !== undefined) {
                        pick(String(typeof id === 'object' ? id.id : id));
                    }
                }, function (error) {
                    console.warn('CustomerGroupsBundle: cannot read the latest entry', error);
                });
            }, 0);
        }, true);
    }

    // Timesheet forms: choosing a project also fills in its customer, which Kimai leaves as it is (there the
    // customer only filters the projects). The customer is set without "change", so Kimai does not reload the
    // projects: the list keeps the projects of every customer, and the chosen one stays selected.
    function customerOfProject() {
        document.addEventListener('change', function (event) {
            const project = event.target;
            if (!(project instanceof HTMLSelectElement) || project.multiple || project.id === '' || project.value === '') {
                return;
            }
            // only a project chosen in the list: while Kimai reloads the projects (e.g. the customer was
            // cleared by hand) it selects the previous one again, and the customer must stay as it is
            if (project.dataset.reloading === '1') {
                return;
            }
            const customer = document.querySelector('select[data-related-select="' + CSS.escape(project.id) + '"]');
            if (customer === null || customer.multiple || !/^timesheet_\w*\[customer\]$/.test(customer.name)) {
                return;
            }
            const option = project.selectedOptions[0];
            if (option === undefined) {
                return;
            }
            const customers = [...customer.options].filter(item => item.value !== '');
            // Kimai's own options carry the customer id; the ones it loads from its API only belong to a group
            // labelled like the customer in the customer list. TomSelect may move the selected option out of
            // its <optgroup>, but keeps the group in its own list of options.
            let match = customers.find(item => item.value === option.dataset.customer);
            if (match === undefined && option.dataset.customer === undefined) {
                let label = option.parentElement instanceof HTMLOptGroupElement ? option.parentElement.label : null;
                const tomselect = project.tomselect;
                const data = tomselect !== undefined ? tomselect.options[project.value] : undefined;
                if (data !== undefined) {
                    const group = tomselect.optgroups[data[tomselect.settings.optgroupField]];
                    label = group !== undefined ? group[tomselect.settings.optgroupLabelField] : label;
                }
                const named = customers.filter(item => item.text === label);
                match = named.length === 1 ? named[0] : undefined;
            }
            if (match === undefined || customer.value === match.value) {
                return;
            }
            if (customer.tomselect !== undefined) {
                customer.tomselect.setValue(match.value, true);
            } else {
                customer.value = match.value;
            }
        });
    }

    function isRequired(select) {
        return select.required || (select.tomselect !== undefined && select.tomselect.isRequired === true);
    }

    // Timesheet forms: the project select that loads the activities of "activity", when both are required
    // (the multi-update form, where both may stay empty to keep the entries as they are, is left alone)
    function projectOfActivity(activity) {
        if (!(activity instanceof HTMLSelectElement) || activity.multiple || activity.id === ''
            || !/^timesheet_\w*\[activity\]$/.test(activity.name)) {
            return null;
        }
        const project = document.querySelector('select[data-related-select="' + CSS.escape(activity.id) + '"]');
        if (project === null || project.multiple || !/^timesheet_\w*\[project\]$/.test(project.name)
            || !isRequired(project) || !isRequired(activity)) {
            return null;
        }

        return project;
    }

    // Without a project Kimai lists the global activities (e.g. "General"), but an entry cannot be saved
    // without a project: the activity stays empty and disabled until a project is chosen. Kimai enables the
    // list again when it loads the activities of the project.
    function lockActivity(activity, project) {
        if (project.value !== '' || activity.tomselect === undefined || activity.dataset.reloading === '1') {
            return;
        }
        if (activity.value !== '') {
            activity.tomselect.clear(true);
        }
        if (!activity.tomselect.isDisabled) {
            activity.tomselect.disable();
        }
        activity.disabled = true;
    }

    // the forms just shown (page or popup) whose project is still empty
    function lockActivities() {
        for (const activity of document.querySelectorAll('select[name^="timesheet_"][name$="[activity]"]')) {
            const project = projectOfActivity(activity);
            if (project !== null) {
                lockActivity(activity, project);
            }
        }
    }

    // Timesheet forms: when Kimai has loaded the activities of the chosen project and selected none (it does
    // only when the project has a single activity, or keeps the previous one if it is in the new list), select
    // the activity of the user's latest entry for that project, if it is in the list. An activity chosen by the
    // user wins; one selected here follows the project: replaced by the latest of the new project, or cleared.
    const autoActivities = new WeakMap();
    let settingActivity = false;

    function setActivity(activity, value) {
        settingActivity = true;
        try {
            if (activity.tomselect === undefined) {
                activity.value = value;
                activity.dispatchEvent(new Event('change', {bubbles: true}));
            } else if (value === '') {
                activity.tomselect.clear();
            } else {
                activity.tomselect.setValue(value);
            }
        } finally {
            settingActivity = false;
        }
    }

    function defaultActivity() {
        // a change outside Kimai's reloads and this script is the user's choice
        document.addEventListener('change', function (event) {
            const activity = event.target;
            if (!settingActivity && autoActivities.has(activity) && activity.dataset.reloading !== '1') {
                autoActivities.delete(activity);
            }
        }, true);

        // "data-reloaded" does not bubble: listen while it goes down to the select
        document.addEventListener('data-reloaded', function (event) {
            const activity = event.target;
            const project = projectOfActivity(activity);
            if (project === null) {
                return;
            }
            // Kimai sets the value before this event, and enables the list after it
            setTimeout(function () {
                const projectId = project.value;
                if (projectId === '') {
                    lockActivity(activity, project);
                    return;
                }
                const current = activity.value;
                const auto = current !== '' && autoActivities.get(activity) === current;
                if ((current !== '' && !auto) || api === null) {
                    return;
                }
                const query = {'projects[]': projectId, size: 1, orderBy: 'begin', order: 'DESC'};
                api.get(TIMESHEETS_URL, query, function (timesheets) {
                    // another project, another reload or a choice of the user in the meantime
                    if (project.value !== projectId || activity.value !== current || activity.dataset.reloading === '1'
                        || (auto && autoActivities.get(activity) !== current)) {
                        return;
                    }
                    const latest = Array.isArray(timesheets) && timesheets.length > 0 ? timesheets[0] : null;
                    const id = latest !== null ? latest.activity : null;
                    let value = id === null || id === undefined ? '' : String(typeof id === 'object' ? id.id : id);
                    if (value !== '' && ![...activity.options].some(option => option.value === value)) {
                        value = '';
                    }
                    // no previous activity for this project: one selected here for another project goes
                    if (value === '') {
                        if (auto) {
                            autoActivities.delete(activity);
                            setActivity(activity, '');
                        }
                        return;
                    }
                    if (value !== current) {
                        setActivity(activity, value);
                    }
                    autoActivities.set(activity, value);
                }, function (error) {
                    console.warn('CustomerGroupsBundle: cannot read the latest entry', error);
                });
            }, 0);
        }, true);
    }

    function init() {
        window.addEventListener('mousedown', toggleGroup, true);
        touchWithoutKeyboard();
        defaultProject();
        customerOfProject();
        defaultActivity();

        const observer = new MutationObserver(function (mutations) {
            const dropdowns = new Set();
            const contents = new Set();
            let newSelects = false;
            for (const mutation of mutations) {
                const target = mutation.target;
                if (target.nodeType !== Node.ELEMENT_NODE) {
                    continue;
                }
                // TomSelect sets the style of the list when opening it and when the window scrolls or resizes
                if (mutation.type === 'attributes') {
                    if (target.classList.contains('ts-dropdown')) {
                        dropdowns.add(target);
                    }
                    continue;
                }
                if (target.classList.contains('ts-dropdown-content')) {
                    contents.add(target);
                }
                // TomSelect puts its box after each select it takes over: a form was shown
                for (const node of mutation.addedNodes) {
                    if (node.nodeType === Node.ELEMENT_NODE
                        && (node.classList.contains('ts-wrapper') || node.querySelector('.ts-wrapper') !== null)) {
                        newSelects = true;
                    }
                }
            }
            if (newSelects) {
                lockActivities();
            }
            for (const content of contents) {
                const tomselect = getTomSelect(content);
                if (tomselect !== null && isProjectSelect(tomselect)) {
                    applyGroups(content, tomselect);
                }
            }
            dropdowns.forEach(fitHeight);
        });
        observer.observe(document.body, {childList: true, subtree: true, attributes: true, attributeFilter: ['style']});
    }

    if (document.body !== null) {
        init();
    } else {
        document.addEventListener('DOMContentLoaded', init);
    }
})();
