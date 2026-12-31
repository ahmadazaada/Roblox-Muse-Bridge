(operation, prompt) => {
  if (location.origin !== 'https://muse.ai' && location.origin !== 'https://www.muse.ai') return 'blocked';
  const visible = node => node.getClientRects().length && getComputedStyle(node).visibility === 'visible';
  const query = selector => [...document.querySelectorAll(selector)].filter(visible);
  if (operation === 'usage') {
    const panels = query('[role="dialog"],aside,[data-testid="usage-panel"]');
    const percentages = new Set();
    for (const panel of panels) {
      const text = panel.innerText;
      if (!/\b(usage|penggunaan|pemakaian)\b/i.test(text)) continue;
      const matches = text.matchAll(/(?:usage|penggunaan|pemakaian)(?:\s+token)?\s*:?\s*(\d{1,3}(?:[.,]\d+)?)\s*%|(\d{1,3}(?:[.,]\d+)?)\s*%\s*(?:used|terpakai|dipakai)\b/gi);
      for (const m of matches) {
        const pct=Number((m[1] || m[2]).replace(',','.'));
        if (pct<=100) percentages.add(Math.ceil(pct));
      }
    }
    return percentages.size===1 ? String([...percentages][0]) : 'unknown';
  }
  if (operation === 'read' || operation === 'delivery') {
    const normalize = s => s.replace(/\s+/g,' ').trim();
    const sent = normalize(prompt);
    if (!sent) return 'waiting';
    const copies=query('button[aria-label="Copy response"],button[aria-label="Salin jawaban"]');
    const anchor=query('span,p,div').filter(n=>!n.children.length && normalize(n.innerText).includes(sent)).at(-1);
    if(operation==='delivery'){
      const transcript=query('main,[role="main"]');
      return anchor || transcript.some(n=>normalize(n.innerText).includes(sent)) ? 'visible':'waiting';
    }
    if(anchor){
      if(query('button[aria-label="Stop generating"],button[aria-label="Stop response"]').length)return 'waiting';
      const marker=anchor.closest('[aria-busy="false"]');
      const copy=copies.find(c=>anchor.compareDocumentPosition(c)&4);
      let message=marker || copy?.parentElement;
      while(message && (!message.contains(anchor) || !message.nextElementSibling?.innerText.trim())){
        message=message.parentElement;
      }
      const row=message?.nextElementSibling;
      if(row && (marker ? row.querySelector('[aria-busy="false"]') : row.querySelector('button[aria-label="More options"]'))){
        if(row.closest('[aria-busy="true"]') || row.querySelector('[aria-busy="true"],textarea,[contenteditable="true"]'))return 'waiting';
        const answer=row.innerText.trim();
        if(answer && !normalize(answer).includes(sent))return 'reply:'+answer;
      }
    }
    if(copies.length)return 'waiting';
    const transcript = query('main,[role="main"]');
    if (transcript.length !== 1) return 'waiting';
    const text = normalize(transcript[0].innerText);
    const at = text.lastIndexOf(sent);
    if (at < 0 || query('[aria-busy="true"],button[aria-label="Stop generating"],button[aria-label="Stop response"]').length) return 'waiting';
    const after = text.slice(at+sent.length).trim();
    const messages = query('[data-message-author-role="assistant"],[data-role="assistant"],[data-testid="assistant-message"],[data-author="assistant"],[data-testid*="assistant-message"],article,[role="article"]');
    const reply = messages.reverse().map(m=>m.innerText.trim()).find(s=>s && after.includes(normalize(s)) && !normalize(s).includes(sent));
    if (reply) return 'reply:'+reply;
    return 'waiting';
  }
  const fields = query('textarea,[contenteditable="true"]').filter(e => !e.disabled && !e.readOnly);
  if (fields.length !== 1) return 'missing';
  const field = fields[0];
  const value = () => (field.value ?? field.innerText).trim();
  if (operation === 'check') return value() ? 'draft' : 'ready';
  if (operation === 'fill') {
    if (value()) return 'draft';
    field.focus();
    if (field instanceof HTMLTextAreaElement) {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(field,prompt);
      field.dispatchEvent(new Event('input',{bubbles:true}));
    } else {
      document.execCommand('insertText',false,prompt);
    }
    return value() === prompt ? 'filled' : 'draft';
  }
  if (operation !== 'send') return 'blocked';
  if (value() !== prompt) return 'draft';
  const buttons = query('button').filter(b => !b.disabled && b.getAttribute('aria-disabled') !== 'true' &&
    (/^(send|send message|kirim|kirim pesan)$/i.test((b.getAttribute('aria-label') || b.title || b.textContent).trim())
      || b.getAttribute('data-testid') === 'send-button'));
  if (buttons.length !== 1) return 'missing';
  buttons[0].click();
  return 'sent';
}
