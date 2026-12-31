// Opt-in build for a local, disposable WebView2 integration check.
use crate::browser::evaluate;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub fn launch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let result = tokio::time::timeout(Duration::from_secs(350), check(&app)).await;
        if matches!(result, Ok(Ok(()))) {
            println!("Verification passed");
            app.exit(0);
        } else {
            eprintln!("WebView2 smoke failed: {result:?}");
            app.exit(1);
        }
    });
}

async fn check(app: &AppHandle) -> Result<(), &'static str> {
    if std::env::args().any(|arg| arg == "--test-account") {
        return test_account(app).await;
    }
    if std::env::args().any(|arg| arg == "--probe") {
        return probe(app).await;
    }
    let w = app.get_webview("main").unwrap();
    let wait = |ms| tokio::time::sleep(Duration::from_millis(ms));
    let eval = |js: &str| evaluate(&w, js.to_owned());
    let mut started = false;
    for _ in 0..15 {
        wait(500).await;
        let state = eval("document.querySelector('#clock')?.textContent || 'missing'").await?;
        if !state.contains("--") && state != "missing" {
            started = true;
            break;
        }
    }
    if !started {
        return Err("IPC or startup");
    }
    if eval(
        r#"(()=>{
        const action=document.querySelector('#liveStart');
        if(!action.disabled)return 'unsafe';
        const sample={...current,connected:[1,2],opened:[1,2]};
        renderHQ(sample,current);
        const enabled=!action.disabled;
        document.querySelector('#team input').click();
        const blocked=action.disabled;
        renderHQ(current,sample);
        return enabled&&blocked?'ok':'bad';
    })()"#,
    )
    .await?
        != "ok"
    {
        return Err("HQ selection");
    }
    let test = eval(
        r#"(()=>{
        const q=id=>document.getElementById(id);
        if (q('slots').querySelectorAll('input[type="checkbox"]').length!==5 || q('mode').value!=='demo') return 'bad';
        for(const i of [5,4,3])q('slot'+i).click();
        if(q('moderator').value!=='2'||q('moderator').options.length!==2||!q('info2').textContent.includes('Moderator'))return 'moderator';
        q('moderator').value='1';
        q('moderator').dispatchEvent(new Event('input',{bubbles:true}));
        if(plan().slots.join()!=='2,1')return 'rotation';
        for(const i of [3,4,5])q('slot'+i).click();
        q('moderator').value='5';
        q('topic').value='Contoh diskusi';
        q('topic').dispatchEvent(new Event('input',{bubbles:true}));
        q('start').click();
        return 'start';
    })()"#,
    )
    .await?;
    if test != "start" {
        return Err("start");
    }
    wait(6000).await;
    let result=eval(r#"(()=>{
        const q=id=>document.getElementById(id);
        if(q('latest').querySelectorAll('.reply').length!==9) return q('status').textContent || 'empty';
        if(!q('records').textContent.includes('Ringkasan'))return 'history';
        q('daily').click();
        q('save').click();
        return 'saved';
    })()"#).await?;
    if result != "saved" {
        return Err("history");
    }
    wait(1200).await;
    if eval("document.querySelector('#footer').textContent.includes('Jadwal aktif')?'yes':'no'")
        .await?
        != "yes"
    {
        return Err("schedule");
    }
    eval("document.querySelector('#stop').click(); 'stop'").await?;
    wait(1200).await;
    if eval("document.querySelector('#stop').hidden?'yes':'no'").await? != "yes" {
        return Err("stop");
    }
    eval(
        r#"(()=>{
        const q=id=>document.getElementById(id);
        q('preset').value='Contoh preset';
        q('savePreset').click();
        return 'preset';
    })()"#,
    )
    .await?;
    wait(1200).await;
    if eval("document.querySelector('#presets').options.length===1?'yes':'no'").await? != "yes" {
        return Err("preset");
    }
    eval(
        r#"(()=>{
        document.querySelector('#workflow').value='broadcast';
        document.querySelector('#start').click();
        return 'broadcast';
    })()"#,
    )
    .await?;
    wait(3600).await;
    if eval("document.querySelectorAll('#latest .reply').length===5 && document.querySelector('#latest').textContent.includes('Contoh preset')?'yes':'no'").await?!="yes"{return Err("broadcast");}
    eval(
        r#"(()=>{
        document.querySelector('#workflow').value='queue';
        document.querySelector('#topic').value='Satu\nDua\nTiga';
        document.querySelector('#start').click();
        return 'queue';
    })()"#,
    )
    .await?;
    wait(2800).await;
    if eval("document.querySelectorAll('#latest .reply').length===3 && document.querySelector('#latest').textContent.includes('Tiga')?'yes':'no'").await?!="yes"{return Err("queue");}
    eval("document.querySelector('#usage3').value='24'; document.querySelector('#usage3').parentNode.querySelector('button').click(); 'quota'").await?;
    wait(1100).await;
    if eval("document.querySelector('#stamp3').textContent.includes('Manual')?'yes':'no'").await?
        != "yes"
    {
        return Err("quota");
    }
    eval("document.querySelector('#workflow').value='relay';document.querySelector('#start').click(); 'relay'").await?;
    wait(3500).await;
    if eval("document.querySelectorAll('#latest .reply').length===5 && document.querySelector('#latest').textContent.includes('Estafet')?'yes':'no'").await?!="yes"{return Err("relay");}
    eval("document.querySelector('#spaceUrl').value='https://muse.ai/example'; document.querySelector('#saveSpace').click();'space'").await?;
    wait(1100).await;
    if eval("document.querySelectorAll('.spaceRow').length===1?'yes':'no'").await? != "yes" {
        return Err("space");
    }
    eval("document.querySelector('#backup').click();'backup'").await?;
    wait(1100).await;
    eval("document.querySelector('.spaceRow button:last-child').click();'delete'").await?;
    wait(1100).await;
    if eval("document.querySelectorAll('.spaceRow').length===0?'yes':'no'").await? != "yes" {
        return Err("delete");
    }
    eval("document.querySelector('#restore').click();'restore'").await?;
    wait(1100).await;
    if eval("document.querySelectorAll('.spaceRow').length===1?'yes':'no'").await? != "yes" {
        return Err("restore");
    }
    eval("document.querySelector('#itemTitle').value='Pesan uji';document.querySelector('#addItem').click();'chat'").await?;
    wait(1200).await;
    if eval("document.querySelector('#board').textContent.includes('Pesan uji')?'yes':'no'").await?
        != "yes"
    {
        return Err("HQ chat");
    }
    eval("document.querySelector('#itemKind').value='task';document.querySelector('#itemKind').dispatchEvent(new Event('change'));document.querySelector('#itemTitle').value='Tugas uji';document.querySelector('#addItem').click();'task'").await?;
    wait(1200).await;
    if eval("document.querySelector('#board').textContent.includes('Tugas uji')?'yes':'no'").await?
        != "yes"
    {
        return Err("HQ task");
    }
    eval("document.querySelector('#startHub').click();'hub'").await?;
    wait(1200).await;
    if eval("document.querySelector('#endpoint').value.startsWith('http://127.0.0.1:')?'yes':'no'")
        .await?
        != "yes"
    {
        return Err("MCP start");
    }
    eval("document.querySelector('#stopHub').click();'stop'").await?;
    wait(1200).await;
    if eval("document.querySelector('#hubDetails').hidden?'yes':'no'").await? != "yes" {
        return Err("MCP stop");
    }
    println!("HQ chat, task and MCP controls passed");
    probe(app).await?;
    crate::browser::open(app, 2)?;
    let second = crate::browser::window(app, 2).ok_or("second profile")?;
    if second.window().label() != "main" || app.webviews().len() != 3 {
        return Err("single-window embedding");
    }
    crate::browser::open(app, 1)?;
    crate::browser::hide(app)?;
    if !app
        .get_window("main")
        .is_some_and(|w| w.webviews().len() == 3)
    {
        return Err("profiles");
    }
    println!("Two profiles in one window, switching and return passed");
    let trends = crate::studio::trends().await?;
    println!("Trends: {} topics", trends.len());
    Ok(())
}

async fn test_account(app: &AppHandle) -> Result<(), &'static str> {
    let state = app.state::<crate::engine::Shared>().inner().clone();
    let panel = app.get_webview("main").ok_or("panel")?;
    for slot in [1, 2] {
        crate::browser::open(app, slot)?;
        let mut ready = false;
        for _ in 0..15 {
            tokio::time::sleep(Duration::from_millis(900)).await;
            if crate::browser::ready(app, slot).await.is_ok() {
                ready = true;
                break;
            }
        }
        if !ready {
            return Err("Chat belum siap");
        }
        state.lock().unwrap().connected.push(slot);
        println!("Slot {slot} siap");
    }
    crate::browser::hide(app)?;
    let original = state.lock().unwrap().data.board.items.len();
    let selection=evaluate(&panel,r#"(()=>{
        for(const i of slots)$('slot'+i).checked=i<=2;
        $('workflow').value='relay';
        $('mode').value='live';
        $('daily').checked=false;
        $('topic').value='Usulkan nama taman kecil bertema kupu-kupu. Jawab maksimal 15 kata.';
        $('preset').value='';
        activeRoom='general';
        preview();
        if($('moderator').value!=='2'||$('moderator').options.length!==2||!$('info2').textContent.includes('Moderator'))return 'bad';
        return JSON.stringify(plan());
    })()"#.into()).await?;
    if selection == "bad" {
        return Err("Moderator");
    }
    let plan = serde_json::from_str(&selection).map_err(|_| "Rencana")?;
    println!("Moderator: 2");
    crate::engine::start(app, &state, &mut state.lock().unwrap(), plan, None)?;
    let mut count = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let e = state.lock().unwrap();
        let run = &e.data.history[0];
        if count != run.replies.len() {
            count = run.replies.len();
            println!("Balasan HQ: {count}");
        }
        if e.cancel.is_none() {
            if run.outcome != "Selesai" {
                println!("{}", run.outcome);
                return Err("Diskusi gagal");
            }
            if count != 2 || e.data.board.items.len() != original + 2 {
                return Err("HQ tidak lengkap");
            }
            break;
        }
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    if evaluate(
        &panel,
        "(()=>{chooseView('hq');return [...document.querySelectorAll('#board .hqItem')].slice(0,2).map(x=>x.textContent).every((x,i)=>x.includes('Muse · Akun '+(2-i))) && document.querySelectorAll('#board .hqItem').length >=2?'ok':'missing'})()".into(),
    )
    .await?
        != "ok"
    {
        return Err("HQ tidak tampil");
    }
    println!("Dua balasan tampil di HQ");
    Ok(())
}

async fn probe(app: &AppHandle) -> Result<(), &'static str> {
    let wait = |ms| tokio::time::sleep(Duration::from_millis(ms));
    crate::browser::open(app, 1)?;
    let slot = crate::browser::window(app, 1).ok_or("slot")?;
    for _ in 0..18 {
        wait(900).await;
        let result=evaluate(&slot,"['https://muse.ai','https://auth.muse.ai'].includes(location.origin) && document.body?.innerText.length>100 ? 'loaded' : location.protocol + ' ' + location.hostname + ' ' + document.readyState + ' ' + (document.body?.innerText.length||0)".into()).await?;
        eprintln!("Public probe: {result}");
        if result == "loaded" {
            println!("Muse public page loaded in disposable WebView2 profile");
            return Ok(());
        }
    }
    Err("Muse navigation")
}
