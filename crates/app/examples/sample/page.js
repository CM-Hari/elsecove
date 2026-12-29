// `bridge` is there in every page of an add-on: act asks its Rust half, onEvent hears from it.
window.heard = [];
bridge.onEvent((name, data) => heard.push(`${name} ${data}`));
bridge.act('about').then(a => { document.querySelector('#on').textContent = `On ${a.server}`; });
