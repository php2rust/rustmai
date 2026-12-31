(function () {
    var mq = window.matchMedia('(max-width: 767px)');
    function sync() {
        var want = mq.matches ? 'mobile' : 'desktop';
        var m = document.cookie.match(/(?:^|; )kimai_vp=([^;]*)/);
        if (m && m[1] === want) { return; }
        document.cookie = 'kimai_vp=' + want + '; path=/; max-age=31536000; SameSite=Lax' + (location.protocol === 'https:' ? '; Secure' : '');
        // cookies blocked? don't reload-loop
        if (document.cookie.indexOf('kimai_vp=' + want) === -1) { return; }
        location.reload();
    }
    sync();
    mq.addEventListener('change', sync);
})();
