window.addEventListener('load',async()=>{
  try {
    await refresh();
    if(document.querySelectorAll('#library button').length!==2) throw Error('UI');
    const [a,b]=state.versions.map(v=>v.id);
    const sample={format:1,saves:[{slot:3,data:'test'}],details:[{slot:3,title:'test'}]};
    await bridge(a,'write',sample);
    if((await bridge(b,'read')).saves.length!==0)throw Error('isolation');
    const saved=await backup(a);
    const copy=await api('restore',{id:b,key:saved.key});
    await bridge(b,'write',copy);
    if(JSON.stringify(await bridge(b,'read'))!==JSON.stringify(sample))throw Error('migration');
    await show('saves');
    if(!document.querySelector('[data-action=restore]'))throw Error('backup list');
    await act('market','beauty');
    if(!document.querySelector('[data-action=getMod]')||!document.getElementById('results').textContent.includes('UCB'))throw Error('beauty catalog');
    if(document.getElementById('results').textContent.includes('任务助手'))throw Error('category filter');
    await act('market','mods');
    const query=document.getElementById('marketQuery');
    query.value='quest';query.dispatchEvent(new Event('input'));
    if(document.querySelectorAll('[data-action=getMod]').length!==1)throw Error('market search');
    await act('market','beauty');
    const search=document.getElementById('marketQuery'), mode=document.getElementById('marketMode');
    search.value='AU美化';search.dispatchEvent(new Event('input'));
    if(document.querySelectorAll('[data-action=getMod]').length!==3)throw Error('AU variants');
    mode.value='links';mode.dispatchEvent(new Event('change'));
    search.value='寿里';search.dispatchEvent(new Event('input'));
    if(!document.querySelector('#results a[href*="sakuramifushika/closeup"]')||document.querySelector('[data-action=getMod]'))throw Error('wiki links');
    await fetch('/result/ok');
  }catch(e){await fetch('/result/'+encodeURIComponent(e.message));}
});
