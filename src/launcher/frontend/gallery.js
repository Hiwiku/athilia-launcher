export function bindGallery(onChange) {
  const names = ['Вишнёвая роща', 'Сад сакуры', 'Зимняя деревня'];
  const images = [...document.querySelectorAll('.landscape img')];
  let current = 0;
  let revision = 0;
  async function move(step) {
    const request = ++revision;
    current = (current + step + images.length) % images.length;
    const image = images[current];
    // Leave the previous frame visible until decoding succeeds.
    try {
      await image.decode();
    } catch {
      if (!image.naturalWidth) return;
    }
    if (request !== revision) return;
    images.forEach(item => item.classList.toggle('active', item === image));
    document.querySelector('#sceneName').textContent = names[current];
    onChange(image);
  }
  document.querySelector('#prev').onclick = () => move(-1);
  document.querySelector('#next').onclick = () => move(1);
  move(0);
}
