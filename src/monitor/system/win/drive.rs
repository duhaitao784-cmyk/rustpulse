use super::clean;
use crate::model::system::SystemDrive;
use std::{
    fs::OpenOptions,
    mem::offset_of,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        BusTypeNvme, BusTypeRAID, BusTypeSas, BusTypeSata, BusTypeScsi, BusTypeUsb,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
            STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
        },
        SystemInformation::GetSystemWindowsDirectoryW,
    },
};

pub(super) fn system_drive() -> SystemDrive {
    let mut drive = SystemDrive::default();
    let mut path = [0u16; 260];
    // SAFETY: 绑定传入切片容量，返回值包含所需字符数或实际写入字符数。
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut path)) } as usize;
    if !(3..path.len()).contains(&n) || path[1] != b':' as u16 || path[2] != b'\\' as u16 {
        return drive;
    }
    let letter = char::from_u32(path[0].into()).filter(char::is_ascii_alphabetic);
    if let Some(letter) = letter {
        drive.mount = Some(format!("{letter}:"));
        read_device(letter, &mut drive);
    }
    drive
}

fn read_device(letter: char, drive: &mut SystemDrive) {
    // 只打开系统卷查询属性，不申请数据读写权限。File 离开作用域时关闭句柄。
    let Ok(volume) = OpenOptions::new()
        .access_mode(0)
        .open(format!(r"\\.\{letter}:"))
    else {
        return;
    };
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut response = [0u8; 4096];
    let mut returned = 0;
    // SAFETY: 同步调用期间句柄有效，输入和输出缓冲区大小均取自实际对象。
    let result = unsafe {
        DeviceIoControl(
            HANDLE(volume.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(std::ptr::from_ref(&query).cast()),
            size_of_val(&query) as u32,
            Some(response.as_mut_ptr().cast()),
            response.len() as u32,
            Some(&mut returned),
            None,
        )
    };
    if result.is_ok()
        && let Some(bytes) = response.get(..returned as usize)
    {
        parse_descriptor(bytes, drive);
    }
}

// 只读取型号和总线，按实际返回长度校验可变长描述符的偏移，不收集序列号。
fn parse_descriptor(data: &[u8], drive: &mut SystemDrive) {
    let field = |index| {
        data.get(index..index + 4)
            .map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
    };
    let Some(size) = field(offset_of!(STORAGE_DEVICE_DESCRIPTOR, Size)) else {
        return;
    };
    if (size as usize) < offset_of!(STORAGE_DEVICE_DESCRIPTOR, RawDeviceProperties) {
        return;
    }
    let Some(bus) = field(offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType)) else {
        return;
    };
    drive.bus = [
        (BusTypeNvme, "NVMe"),
        (BusTypeSata, "SATA"),
        (BusTypeUsb, "USB"),
        (BusTypeSas, "SAS"),
        (BusTypeScsi, "SCSI"),
        (BusTypeRAID, "RAID"),
    ]
    .into_iter()
    .find_map(|(id, name)| (bus == id.0 as u32).then_some(name));
    if let Some(offset) = field(offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset))
        && offset as usize >= offset_of!(STORAGE_DEVICE_DESCRIPTOR, RawDeviceProperties)
        && let Some(tail) = data.get(offset as usize..data.len().min(size as usize))
        && let Some(len) = tail.iter().position(|&v| v == 0)
        && let Ok(model) = std::str::from_utf8(&tail[..len])
    {
        drive.model = clean(model.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_invalid_model_offsets_and_truncated_strings() {
        let mut bytes = [0u8; 80];
        let product = offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset);
        let size = offset_of!(STORAGE_DEVICE_DESCRIPTOR, Size);
        let bus = offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType);
        bytes[size..size + 4].copy_from_slice(&80u32.to_le_bytes());
        bytes[bus..bus + 4].copy_from_slice(&BusTypeNvme.0.to_le_bytes());
        bytes[48..58].copy_from_slice(b" Test SSD\0");
        for offset in [0u32, 1, 80, u32::MAX] {
            bytes[product..product + 4].copy_from_slice(&offset.to_le_bytes());
            let mut drive = SystemDrive::default();
            parse_descriptor(&bytes, &mut drive);
            assert_eq!(drive.bus, Some("NVMe"));
            assert!(drive.model.is_none());
        }
        bytes[product..product + 4].copy_from_slice(&48u32.to_le_bytes());
        for end in 0..58 {
            let mut drive = SystemDrive::default();
            parse_descriptor(&bytes[..end], &mut drive);
            assert!(drive.model.is_none());
        }
        let mut drive = SystemDrive::default();
        parse_descriptor(&bytes, &mut drive);
        assert_eq!(drive.model.as_deref(), Some("Test SSD"));
        bytes[size..size + 4].copy_from_slice(&50u32.to_le_bytes());
        let mut drive = SystemDrive::default();
        parse_descriptor(&bytes, &mut drive);
        assert!(drive.model.is_none());
    }
}
