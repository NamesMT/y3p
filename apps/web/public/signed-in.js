function signedIn(messages) {
  const address = location.href
  history.replaceState(null, '', location.pathname)
  const state = new URLSearchParams(new URL(address).hash.slice(1)).get('state')
  const channel = new BroadcastChannel(`sign-in-${state}`)
  const timer = setTimeout(() => {
    channel.close()
    const language = navigator.language.split('-')[0]
    document.documentElement.lang = messages[language] ? language : 'en'
    document.body.textContent = messages[language] || messages.en
  }, 3000)
  channel.onmessage = ({ data }) => {
    if (data === 'received') {
      clearTimeout(timer)
      channel.close()
      window.close()
    }
  }
  channel.postMessage(address)
}
signedIn({})
