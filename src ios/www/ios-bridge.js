(function () {
  function shareGifFile(blob, name) {
    var cap = window.Capacitor;
    function fallback() {
      var a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = name;
      document.body.appendChild(a);
      a.click();
      setTimeout(function () { if (a.parentNode) a.parentNode.removeChild(a); }, 500);
    }
    if (!cap || !cap.Plugins || !cap.Plugins.Filesystem) { fallback(); return; }
    var reader = new FileReader();
    reader.onerror = fallback;
    reader.onload = function () {
      var data = String(reader.result || "").split(",")[1] || "";
      cap.Plugins.Filesystem.writeFile({
        path: name,
        data: data,
        directory: "DOCUMENTS",
        recursive: true
      }).then(function (res) {
        if (cap.Plugins.Share && cap.Plugins.Share.share) {
          return cap.Plugins.Share.share({ files: [res.uri] });
        }
      }).catch(fallback);
    };
    reader.readAsDataURL(blob);
  }
  window.__flaminNativeSave = shareGifFile;
  window.__flaminNativeShare = shareGifFile;
})();
