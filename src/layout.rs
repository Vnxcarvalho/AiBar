//! Contas de posição na barra de tarefas, em pixels (sem interface).

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Span { pub left: i32, pub right: i32 }

/// O grupo de ícones e até onde vai o espaço livre de cada lado.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Zones { pub icons: Span, pub free_left: i32, pub free_right: i32 }

impl Zones {
    pub fn left_room(&self) -> i32 { self.icons.left - self.free_left }
    pub fn right_room(&self) -> i32 { self.free_right - self.icons.right }
    pub fn middle(&self) -> i32 { (self.icons.left + self.icons.right) / 2 }
}

pub const PAD: i32 = 8; // respiro até os ícones e entre cartões

/// `icons`: Iniciar, pesquisa, programas. `others`: outros botões, como o do clima.
pub fn measure(icons: &[Span], others: &[Span], min: i32, max: i32) -> Zones {
    // Pelo centro: a seta do relógio começa 1px antes da área dele.
    let list = || icons.iter().filter(|b| (b.left + b.right) / 2 < max);
    // Sem ícones medidos (barra oculta), tudo fica à esquerda do relógio.
    let group = Span { left: list().map(|b| b.left).min().unwrap_or(max), right: list().map(|b| b.right).max().unwrap_or(max) };
    Zones {
        icons: group,
        free_left: others.iter().filter(|o| o.right <= group.left).map(|o| o.right).fold(min, i32::max),
        free_right: others.iter().filter(|o| o.left >= group.right).map(|o| o.left).fold(max, i32::min),
    }
}

/// Largura máxima de cada cartão, dividindo o espaço de um lado por igual.
pub fn room_each(room: i32, count: usize) -> i32 {
    if count == 0 { 0 } else { (room - PAD * (count as i32 + 1)) / count as i32 }
}

/// Bordas direitas dos cartões (na ordem da tela) encostados à esquerda de `edge`.
pub fn stack_left_of(mut edge: i32, widths: &[i32]) -> Vec<i32> {
    let mut rights: Vec<_> = widths.iter().rev().map(|w| { let r = edge - PAD; edge = r - w; r }).collect();
    rights.reverse();
    rights
}

/// Idem, encostados à direita de `edge`.
pub fn stack_right_of(mut edge: i32, widths: &[i32]) -> Vec<i32> {
    widths.iter().map(|w| { edge += PAD + w; edge }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(left: i32, right: i32) -> Span { Span { left, right } }

    #[test]
    fn mede_ignorando_o_relogio() {
        let z = measure(&[s(640, 700), s(700, 1290), s(1599, 1640)], &[s(10, 200)], 0, 1600);
        assert_eq!(z, Zones { icons: s(640, 1290), free_left: 200, free_right: 1600 });
        assert_eq!((z.left_room(), z.right_room()), (440, 310));
    }
    #[test]
    fn sem_icones_fica_no_relogio() { assert_eq!(measure(&[], &[], 0, 1600).icons, s(1600, 1600)); }
    #[test]
    fn empilha_sem_sobrepor() {
        assert_eq!(stack_left_of(640, &[100, 200]), [424, 632]);
        assert_eq!(stack_right_of(1290, &[100, 200]), [1398, 1606]);
        assert_eq!(room_each(440, 2), 208);
        assert_eq!(room_each(440, 0), 0);
    }
}
