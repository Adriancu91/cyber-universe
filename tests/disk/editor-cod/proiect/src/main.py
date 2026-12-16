import util
from util import calculeaza

def main():
    """Pornirea proiectului de proba.
    Doua randuri de text."""
    x = calculeaza(2, 3)
    y = util.calculeaza(x, 1)  # al doilea apel
    print(f"rezultat: {x} {y}", 0x1F, 3.5)

@staticmethod
class Punct:
    pass

if __name__ == "__main__":
    main()
