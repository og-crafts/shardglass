"""Drives the built app in a virtual display: `desk window`. No cluster is needed: it checks the window, the keychain fallback and the kit."""
import sys; sys.path.insert(0, "/app/kit/checks")
from wd import App
a = App()
try:
    a.find("//h1[normalize-space(.)='Clusters']"); a.shot("1-clusters"); print("start ok")
    a.btn("Add a cluster"); a.type("//dialog//label[starts-with(.,'Name')]//input", "local"); a.type("//dialog//label[starts-with(.,'Address')]//input", "http://127.0.0.1:9"); a.shot("2-form"); a.btn("Save")
    a.find("//button[normalize-space(.)='local']"); a.wait(lambda: "unreachable" in a.text(), 20, "an unreachable cluster says so"); a.shot("3-card"); print("cluster ok")
    a.btn("local"); a.find("//h1[starts-with(normalize-space(.),'local')]"); a.shot("4-overview"); a.btn("Assistant"); a.find("//aside"); a.shot("5-assistant"); print("overview ok")
    a.btn("Settings"); a.js("const s=document.querySelector('.pane select');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(s,'dark');s.dispatchEvent(new Event('change',{bubbles:true}))"); a.wait(lambda: a.js("return document.documentElement.dataset.theme") == "dark", 5, "dark"); a.shot("6-dark"); print("dark ok")
    a.click("//summary[@aria-label='Menu']"); a.btn("About Shardglass"); a.find("//dialog//h2"); a.shot("7-about"); a.btn("Close"); print("about ok")
    assert a.js("return window.__TAURI_INTERNALS__.invoke('update_configured').then(x => x === false)"); print("native ok")
finally: a.close()
