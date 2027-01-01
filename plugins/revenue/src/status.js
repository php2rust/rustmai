this.form.querySelector('.invoice-write-off')?.classList.toggle('d-none', this.value !== 'written_off');
const list = this.form.querySelector('.invoice-payment-list');
if (list !== null) {
    const rows = () => [...list.querySelectorAll('.invoice-payment-row')];
    const fields = (row) => row.querySelectorAll('input');
    const round = (value) => Math.round(value * 100) / 100;
    const sum = Number(list.dataset.sum);
    const rest = round(Number(list.dataset.claim) - sum);
    if (this.value === 'paid' && rest > 0) {
        let row = rows().find((item) => fields(item)[1].value.trim() === '');
        if (row === undefined) {
            list.parentElement.querySelector('.invoice-payment-add').click();
            row = rows().pop();
        }
        const [date, amount] = fields(row);
        const now = new Date();
        date.value = date.value || [now.getFullYear(), String(now.getMonth() + 1).padStart(2, '0'), String(now.getDate()).padStart(2, '0')].join('-');
        amount.value = new Intl.NumberFormat(document.documentElement.lang || 'en', {minimumFractionDigits: 2, useGrouping: false}).format(rest);
        row.dataset.auto = amount.value;
        row.dataset.rest = rest;
        list.dataset.sum = round(sum + rest);
    } else if (this.value !== 'paid') {
        const row = rows().find((item) => item.dataset.auto !== undefined && item.dataset.auto === fields(item)[1].value);
        if (row !== undefined) {
            list.dataset.sum = round(sum - Number(row.dataset.rest));
            if (rows().length > 1) {
                row.remove();
            } else {
                fields(row).forEach((field) => { field.value = ''; });
                delete row.dataset.auto;
            }
        }
    }
    // Hinweise und Beträge auffrischen
    list.dispatchEvent(new Event('input'));
}
