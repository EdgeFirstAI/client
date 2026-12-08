"""
EdgeFirst Studio Python client stubs.

Install: ``pip install edgefirst-client`` (includes the ``edgefirst-client``
CLI).

Tutorials: ``examples/README.md`` in the GitHub repository.
CLI reference: ``CLI.md``.
"""

from __future__ import annotations

from datetime import datetime
from enum import Enum
from pathlib import Path
from typing import (
    Any,
    Callable,
    Dict,
    List,
    Optional,
    Sequence,
    Tuple,
    Union,
    overload,
)

from polars import DataFrame

#: Progress callback for long-running operations.
#:
#: This type represents a callback function that receives progress information
#: for operations like file uploads, downloads, or dataset processing. The
#: callback receives the current count, total count, and an optional status
#: message. Two call signatures are supported for backwards compatibility:
#:
#: - ``callback(current, total)`` — legacy 2-arg form
#: - ``callback(current, total, status)`` — extended form (v2.8.0+)
#:
#: Examples:
#:     >>> def progress_callback(current: int, total: int) -> None:
#:     ...     percentage = (current / total) * 100.0
#:     ...     print(f"Progress: {percentage:.1f}% ({current}/{total})")
#:     >>>
#:     >>> client.upload_dataset("/path/to/data", "ds-abc123",
#:     ...                      progress=progress_callback)
Progress = Callable[[int, int], None] | Callable[[int, int, str | None], None]

class Parameter:
    """
    Represents a parameter value that can be an integer, float, boolean,
    string, array, or object (dictionary).

    This class provides Python magic methods for type conversions and
    comparisons, making it behave like native Python types.

    Examples:
        >>> # Create Parameters using static constructors
        >>> p_int = Parameter.integer(42)
        >>> p_real = Parameter.real(3.14)
        >>> p_bool = Parameter.boolean(True)
        >>> p_str = Parameter.string("hello")
        >>> p_array = Parameter.array([1, 2, 3])
        >>> p_obj = Parameter.object({"key": "value"})
        >>>
        >>> # Type conversions
        >>> int(p_int)  # Returns: 42
        >>> float(p_int)  # Returns: 42.0
        >>> float(p_real)  # Returns: 3.14
        >>> int(p_real)  # Returns: 3
        >>>
        >>> # Type checking
        >>> p_real.is_real()  # Returns: True
        >>> p_real.type_name()  # Returns: "Real"
        >>>
        >>> # Equality with tolerance for floats
        >>> p_real = Parameter.real(0.75)
        >>> p_real == 0.75  # Returns: True (with tolerance)
        >>> p_real == 0.75000000001  # Returns: True (within epsilon)
    """

    @staticmethod
    def integer(value: int) -> "Parameter":
        """Create an Integer parameter."""
        ...

    @staticmethod
    def real(value: float) -> "Parameter":
        """Create a Real (float) parameter."""
        ...

    @staticmethod
    def boolean(value: bool) -> "Parameter":
        """Create a Boolean parameter."""
        ...

    @staticmethod
    def string(value: str) -> "Parameter":
        """Create a String parameter."""
        ...

    @staticmethod
    def array(values: List[Any]) -> "Parameter":
        """
        Create an Array parameter from a Python list.

        Values in the list will be converted to Parameters recursively.
        """
        ...

    @staticmethod
    def object(values: Dict[str, Any]) -> "Parameter":
        """
        Create an Object parameter from a Python dictionary.

        Values in the dict will be converted to Parameters recursively.
        """
        ...

    def is_integer(self) -> bool:
        """Check if this is an Integer parameter."""
        ...

    def is_real(self) -> bool:
        """Check if this is a Real parameter."""
        ...

    def is_boolean(self) -> bool:
        """Check if this is a Boolean parameter."""
        ...

    def is_string(self) -> bool:
        """Check if this is a String parameter."""
        ...

    def is_array(self) -> bool:
        """Check if this is an Array parameter."""
        ...

    def is_object(self) -> bool:
        """Check if this is an Object parameter."""
        ...

    def type_name(self) -> str:
        """
        Get the variant type name.

        Returns one of: "Integer", "Real", "Boolean", "String",
        "Array", "Object"
        """
        ...

    def variant_type(self) -> str:
        """
        Get the variant type name.

        Returns one of: "Integer", "Real", "Boolean", "String",
        "Array", "Object"

        This is an alias for type_name() for consistency with Rust API.
        """
        ...

    def as_integer(self) -> Optional[int]:
        """
        Extract as Python int if this is an Integer parameter.

        Returns None if this is not an Integer parameter.

        Examples:
            >>> p = Parameter.integer(42)
            >>> p.as_integer()  # Returns: 42
            >>> Parameter.real(3.14).as_integer()  # Returns: None
        """
        ...

    def as_real(self) -> Optional[float]:
        """
        Extract as Python float if this is a Real parameter.

        Returns None if this is not a Real parameter.

        Examples:
            >>> p = Parameter.real(3.14)
            >>> p.as_real()  # Returns: 3.14
            >>> Parameter.integer(42).as_real()  # Returns: None
        """
        ...

    def as_boolean(self) -> Optional[bool]:
        """
        Extract as Python bool if this is a Boolean parameter.

        Returns None if this is not a Boolean parameter.

        Examples:
            >>> p = Parameter.boolean(True)
            >>> p.as_boolean()  # Returns: True
            >>> Parameter.integer(1).as_boolean()  # Returns: None
        """
        ...

    def as_string(self) -> Optional[str]:
        """
        Extract as Python str if this is a String parameter.

        Returns None if this is not a String parameter.

        Examples:
            >>> p = Parameter.string("hello")
            >>> p.as_string()  # Returns: "hello"
            >>> Parameter.integer(42).as_string()  # Returns: None
        """
        ...

    def as_array(self) -> Optional[List[Any]]:
        """
        Extract as Python list if this is an Array parameter.

        Returns None if this is not an Array parameter.
        Elements are converted to native Python types recursively.

        Examples:
            >>> p = Parameter.array([
            ...     Parameter.integer(1),
            ...     Parameter.real(2.5),
            ...     Parameter.string("test")
            ... ])
            >>> p.as_array()  # Returns: [1, 2.5, "test"]
            >>> Parameter.integer(42).as_array()  # Returns: None
        """
        ...

    def as_object(self) -> Optional[Dict[str, Any]]:
        """
        Extract as Python dict if this is an Object parameter.

        Returns None if this is not an Object parameter.
        Values are converted to native Python types recursively.

        Examples:
            >>> p = Parameter.object({
            ...     "count": Parameter.integer(42),
            ...     "ratio": Parameter.real(3.14)
            ... })
            >>> p.as_object()  # Returns: {"count": 42, "ratio": 3.14}
            >>> Parameter.integer(42).as_object()  # Returns: None
        """
        ...

    def __int__(self) -> int:
        """Convert to Python int (works for Integer, Real, Boolean)."""
        ...

    def __float__(self) -> float:
        """Convert to Python float (works for Integer, Real, Boolean)."""
        ...

    def __bool__(self) -> bool:
        """Convert to Python bool (works for all types)."""
        ...

    def __str__(self) -> str:
        """
        Convert to Python string.

        For String parameters, returns the plain string value without
        decoration.
        For other types, returns a descriptive representation.

        Examples:
            >>> str(Parameter.string("hello"))  # Returns: "hello"
            >>> str(Parameter.integer(42))      # Returns: "Integer(42)"
        """
        ...

    def __repr__(self) -> str:
        """
        Python representation (always descriptive).

        Examples:
            >>> repr(Parameter.string("hello"))  # Returns: "String(hello)"
            >>> repr(Parameter.integer(42))      # Returns: "Integer(42)"
        """
        ...

    def __eq__(self, other: Any) -> bool:
        """
        Equality comparison with type coercion.

        For numeric types (Integer, Real), compares with tolerance
        (epsilon=1e-9).
        """
        ...

    def get(self, key: str, default: Any = None) -> Any:
        """
        Get value by key with optional default (Object only).

        Works like dict.get() - returns the value if key exists,
        otherwise returns the default value.

        Args:
            key: The key to lookup
            default: Value to return if key doesn't exist (default: None)

        Returns:
            The value converted to native Python types, or default if
            key not found

        Raises:
            TypeError: If parameter is not an Object

        Examples:
            >>> obj = Parameter.object({"model": Parameter.string("yolo")})
            >>> obj.get("model")  # Returns: "yolo"
            >>> obj.get("missing")  # Returns: None
            >>> obj.get("missing", "default")  # Returns: "default"
        """
        ...

    def keys(self) -> List[str]:
        """
        Get dictionary keys (Object only).

        Returns:
            List of keys in the object

        Raises:
            TypeError: If parameter is not an Object

        Examples:
            >>> obj = Parameter.object({"a": 1, "b": 2})
            >>> obj.keys()  # Returns: ["a", "b"]
        """
        ...

    def values(self) -> List[Any]:
        """
        Get dictionary values (Object only).

        Returns:
            List of values converted to native Python types

        Raises:
            TypeError: If parameter is not an Object

        Examples:
            >>> obj = Parameter.object({
            ...     "a": Parameter.integer(1),
            ...     "b": Parameter.integer(2)
            ... })
            >>> obj.values()  # Returns: [1, 2]
        """
        ...

    def items(self) -> List[Tuple[str, Any]]:
        """
        Get dictionary items as (key, value) tuples (Object only).

        Returns:
            List of (key, value) tuples with values converted to
            native Python types

        Raises:
            TypeError: If parameter is not an Object

        Examples:
            >>> obj = Parameter.object({
            ...     "a": Parameter.integer(1),
            ...     "b": Parameter.integer(2)
            ... })
            >>> obj.items()  # Returns: [("a", 1), ("b", 2)]
        """
        ...

#: Type alias for parameter values used in metrics and configurations
ParameterValue = Union[str, float, bool]
ParameterDict = Dict[
    str,
    Union[
        Parameter,
        ParameterValue,
        List[ParameterValue],
        Dict[str, ParameterValue],
    ],
]

class Error(Exception): ...

class ParameterValidationError(ValueError):
    """A training launch failed validation.

    Raised by :py:meth:`Client.start_training_session` and
    :py:meth:`Client.preview_training_session` before anything is
    submitted. The message lists every problem found.
    """

    issues: List[Tuple[str, str]]
    """A ``(path, message)`` pair for each problem, at the parameter path
    or request field (such as ``dataset_id``) it concerns."""

class ProjectID:
    """Unique identifier for a project within EdgeFirst Studio.

    Projects contain datasets, experiments, and models within an
    organization. Can be constructed from an integer, a prefixed hex
    string (e.g., ``"p-def456"``), or another ``ProjectID`` instance.

    Examples:
        >>> project_id = ProjectID("p-def456")
        >>> project_id = ProjectID(0xDEF456)
        >>> project_id = ProjectID.from_str("p-def456")
        >>> int(project_id)
        14611542
        >>> str(project_id)
        'p-def456'

    Note:
        Internally a ProjectID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        project IDs.
    """

    def __init__(self, value: Union[int, str, "ProjectID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "ProjectID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class DatasetID:
    """Unique identifier for a dataset within a project.

    Datasets contain collections of images, annotations, and other data used
    for machine learning experiments. Can be constructed from an integer, a
    prefixed hex string (e.g., ``"ds-456def"``), or another ``DatasetID``
    instance.

    Examples:
        >>> dataset_id = DatasetID("ds-456def")
        >>> dataset_id = DatasetID(0x456DEF)
        >>> dataset_id = DatasetID.from_str("ds-456def")
        >>> int(dataset_id)
        4550127
        >>> str(dataset_id)
        'ds-456def'

    Note:
        Internally a DatasetID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        dataset IDs.
    """

    def __init__(self, value: Union[int, str, "DatasetID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "DatasetID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class ExperimentID:
    """Unique identifier for an experiment within a project.

    Experiments represent individual machine learning experiments with specific
    configurations, datasets, and results. Can be constructed from an integer,
    a prefixed hex string (e.g., ``"exp-456def"``), or another ``ExperimentID``
    instance.

    Examples:
        >>> exp_id = ExperimentID("exp-456def")
        >>> exp_id = ExperimentID(0x456DEF)
        >>> exp_id = ExperimentID.from_str("exp-456def")
        >>> int(exp_id)
        4550127
        >>> str(exp_id)
        'exp-456def'

    Note:
        Internally an ExperimentID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        experiment IDs.
    """

    def __init__(self, value: Union[int, str, "ExperimentID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "ExperimentID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class OrganizationID:
    """Unique identifier for an organization in EdgeFirst Studio.

    Organizations are the top-level containers for users, projects, and
    resources in EdgeFirst Studio. Can be constructed from an integer, a
    prefixed hex string (e.g., ``"org-abc123"``), or another ``OrganizationID``
    instance.

    Examples:
        >>> org_id = OrganizationID("org-abc123")
        >>> org_id = OrganizationID(0xABC123)
        >>> org_id = OrganizationID.from_str("org-abc123")
        >>> int(org_id)
        11256099
        >>> str(org_id)
        'org-abc123'

    Note:
        Internally an OrganizationID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        organization IDs.
    """

    def __init__(self, value: Union[int, str, "OrganizationID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "OrganizationID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class SampleID:
    """Unique identifier for a sample in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"s-6c5b4a"``), or another ``SampleID`` instance.

    Examples:
        >>> sample_id = SampleID("s-6c5b4a")
        >>> sample_id = SampleID(0x6C5B4A)
        >>> sample_id = SampleID.from_str("s-6c5b4a")
        >>> int(sample_id)
        7101258
        >>> str(sample_id)
        's-6c5b4a'

    Note:
        Internally a SampleID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        sample IDs.
    """

    def __init__(self, value: Union[int, str, "SampleID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "SampleID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class AnnotationSetID:
    """Unique identifier for an annotation set in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"as-3d2c1b"``), or another ``AnnotationSetID`` instance.

    Examples:
        >>> as_id = AnnotationSetID("as-3d2c1b")
        >>> as_id = AnnotationSetID(0x3D2C1B)
        >>> as_id = AnnotationSetID.from_str("as-3d2c1b")
        >>> int(as_id)
        4008987
        >>> str(as_id)
        'as-3d2c1b'

    Note:
        Internally an AnnotationSetID is an unsigned 64-bit integer. This
        class handles translating between integer and string representations
        of annotation set IDs.
    """

    def __init__(self, value: Union[int, str, "AnnotationSetID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "AnnotationSetID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class TaskID:
    """Unique identifier for a task in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"task-abc123"``), or another ``TaskID`` instance.

    Examples:
        >>> task_id = TaskID("task-abc123")
        >>> task_id = TaskID(0xABC123)
        >>> task_id = TaskID.from_str("task-abc123")
        >>> int(task_id)
        11256099
        >>> str(task_id)
        'task-abc123'

    Note:
        Internally a TaskID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        task IDs.
    """

    def __init__(self, value: Union[int, str, "TaskID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "TaskID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class BackgroundTaskID:
    """A background task id in the ``bt-`` form used by Studio apps.

    This is the same identity as :class:`TaskID`, written the way an app sees
    it. Studio launches every app with its own task id in the environment and
    uses the same form in log URLs (``/logs/bt-55b5``) and cloud-batch job
    names. Use :meth:`to_task_id` to get the form the task APIs accept, rather
    than decoding the hex by hand.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"bt-55b5"``), or another ``BackgroundTaskID`` instance.

    Examples:
        >>> bt = BackgroundTaskID("bt-55b5")
        >>> int(bt)
        21941
        >>> str(bt)
        'bt-55b5'
        >>> str(bt.to_task_id())
        'task-55b5'

    Note:
        Parsing is strict about the prefix: a ``"task-..."`` string is rejected
        here, and vice versa, even though both carry the same value. Convert
        explicitly rather than passing the strings around interchangeably.
    """

    def __init__(self, value: Union[int, str, "BackgroundTaskID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "BackgroundTaskID": ...
    def to_task_id(self) -> "TaskID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class TrainingSessionID:
    """Unique identifier for a training session within an experiment.

    Training sessions represent individual training runs with specific
    hyperparameters and configurations. Can be constructed from an integer,
    a prefixed hex string (e.g., ``"t-abc123"``), or another
    ``TrainingSessionID`` instance.

    Examples:
        >>> training_id = TrainingSessionID("t-abc123")
        >>> training_id = TrainingSessionID(0xABC123)
        >>> training_id = TrainingSessionID.from_str("t-abc123")
        >>> int(training_id)
        11256099
        >>> str(training_id)
        't-abc123'

    Note:
        Internally a TrainingSessionID is an unsigned 64-bit integer. This
        class handles translating between integer and string representations
        of training session IDs.
    """

    def __init__(
        self, value: Union[int, str, "TrainingSessionID"]
    ) -> None: ...
    @staticmethod
    def from_str(s: str) -> "TrainingSessionID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class ValidationSessionID:
    """Unique identifier for a validation session within an experiment.

    Validation sessions represent model validation runs that evaluate trained
    models against test datasets. Can be constructed from an integer, a
    prefixed hex string (e.g., ``"v-deadbeef"``), or another
    ``ValidationSessionID`` instance.

    Examples:
        >>> validation_id = ValidationSessionID("v-deadbeef")
        >>> validation_id = ValidationSessionID(0xDEADBEEF)
        >>> validation_id = ValidationSessionID.from_str("v-deadbeef")
        >>> int(validation_id)
        3735928559
        >>> str(validation_id)
        'v-deadbeef'

    Note:
        Internally a ValidationSessionID is an unsigned 64-bit integer. This
        class handles translating between integer and string representations
        of validation session IDs.
    """

    def __init__(
        self, value: Union[int, str, "ValidationSessionID"]
    ) -> None: ...
    @staticmethod
    def from_str(s: str) -> "ValidationSessionID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class SnapshotID:
    """Unique identifier for a snapshot in EdgeFirst Studio.

    Snapshots represent saved states of datasets or model checkpoints.
    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"ss-abc123"``), or another ``SnapshotID`` instance.

    Examples:
        >>> snapshot_id = SnapshotID("ss-abc123")
        >>> snapshot_id = SnapshotID(0xABC123)
        >>> snapshot_id = SnapshotID.from_str("ss-abc123")
        >>> int(snapshot_id)
        11256099
        >>> str(snapshot_id)
        'ss-abc123'

    Note:
        Internally a SnapshotID is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        snapshot IDs.
    """

    def __init__(self, value: Union[int, str, "SnapshotID"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "SnapshotID": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class ImageId:
    """Unique identifier for an image in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"im-4c3b2a"``), or another ``ImageId`` instance.

    Examples:
        >>> image_id = ImageId("im-4c3b2a")
        >>> image_id = ImageId(0x4C3B2A)
        >>> image_id = ImageId.from_str("im-4c3b2a")
        >>> int(image_id)
        4995882
        >>> str(image_id)
        'im-4c3b2a'

    Note:
        Internally an ImageId is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        image IDs.
    """

    def __init__(self, value: Union[int, str, "ImageId"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "ImageId": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class SequenceId:
    """Unique identifier for a sequence in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"se-7f6e5d"``), or another ``SequenceId`` instance.

    Examples:
        >>> seq_id = SequenceId("se-7f6e5d")
        >>> seq_id = SequenceId(0x7F6E5D)
        >>> seq_id = SequenceId.from_str("se-7f6e5d")
        >>> int(seq_id)
        8351325
        >>> str(seq_id)
        'se-7f6e5d'

    Note:
        Internally a SequenceId is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        sequence IDs.
    """

    def __init__(self, value: Union[int, str, "SequenceId"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "SequenceId": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class AppId:
    """Unique identifier for an application in EdgeFirst Studio.

    Can be constructed from an integer, a prefixed hex string (e.g.,
    ``"app-2e1d0c"``), or another ``AppId`` instance.

    Examples:
        >>> app_id = AppId("app-2e1d0c")
        >>> app_id = AppId(0x2E1D0C)
        >>> app_id = AppId.from_str("app-2e1d0c")
        >>> int(app_id)
        3022092
        >>> str(app_id)
        'app-2e1d0c'

    Note:
        Internally an AppId is an unsigned 64-bit integer. This class
        handles translating between integer and string representations of
        application IDs.
    """

    def __init__(self, value: Union[int, str, "AppId"]) -> None: ...
    @staticmethod
    def from_str(s: str) -> "AppId": ...
    @property
    def value(self) -> int: ...
    def __int__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

# Type aliases for User ID patterns (TypeUID = Type User ID)
ProjectUID = Union[ProjectID, int, str]
DatasetUID = Union[DatasetID, int, str]
ExperimentUID = Union[ExperimentID, int, str]
OrganizationUID = Union[OrganizationID, int, str]
SampleUID = Union[SampleID, int, str]
AnnotationSetUID = Union[AnnotationSetID, int, str]
TaskUID = Union[TaskID, int, str]
TrainingSessionUID = Union[TrainingSessionID, int, str]
ValidationSessionUID = Union[ValidationSessionID, int, str]
SnapshotUID = Union[SnapshotID, int, str]
ImageUID = Union[ImageId, int, str]
SequenceUID = Union[SequenceId, int, str]
AppUID = Union[AppId, int, str]

class Organization:
    """
    Organization information and metadata.

    Each user belongs to an organization which contains projects, datasets,
    and other resources. Organizations provide isolated workspaces for teams
    and manage resource quotas and billing.

    Examples:
        >>> # Access organization details
        >>> org = client.organization()
        >>> print(f"Organization: {org.name} (ID: {org.id})")
        >>> print(f"Available credits: {org.credits}")
    """
    @property
    def id(self) -> OrganizationID:
        """
        The unique identifier for the organization.
        """
        ...

    @property
    def name(self) -> str:
        """
        The name of the organization.
        """
        ...

    @property
    def credits(self) -> float:
        """
        The organization's most recent monthly credit.

        A float, matching the server's own type. Note this is not the spendable
        balance -- see ``Client.usage_summary()`` for that.
        """
        ...

class Project:
    """
    The project class represents a project in the EdgeFirst Studio.  A project
    contains datasets, experiments, and other resources related to a specific
    task or workflow.
    """

    @property
    def id(self) -> ProjectID:
        """
        The unique identifier for the project.
        """
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Project.id)`` instead. This property will be removed
            in a future version.
        """
        ...

    @property
    def name(self) -> str:
        """
        The name of the project.
        """
        ...

    @property
    def description(self) -> str:
        """
        The description of the project.
        """
        ...

    def datasets(
        self,
        client_or_name: Optional[Union[Client, str]] = None,
        name: Optional[str] = None,
    ) -> List[Dataset]:
        """
        List the datasets in the project.

        New API (v2.6.0+): Uses embedded client reference.

        Args:
            client_or_name: Deprecated client, or a dataset name filter string.
            name: The name of the dataset to filter by.

        Returns:
            A list of datasets in the project.

        .. deprecated::
            Passing ``client`` parameter is deprecated.
            Use ``project.datasets()`` directly instead.
        """
        ...

    def experiments(
        self,
        client_or_name: Optional[Union[Client, str]] = None,
        name: Optional[str] = None,
    ) -> List[Experiment]:
        """
        List the experiments in the project.

        New API (v2.6.0+): Uses embedded client reference.

        Args:
            client_or_name: Deprecated client, or an experiment name filter
                            string.
            name: The name of the experiment to filter by.

        Returns:
            A list of experiments in the project.

        .. deprecated::
            Passing ``client`` parameter is deprecated.
            Use ``project.experiments()`` directly instead.
        """
        ...

    def validation_sessions(
        self, client: Optional[Client] = None
    ) -> List[ValidationSession]:
        """
        List the validation sessions in the project.

        New API (v2.6.0+): Uses embedded client reference.

        Args:
            client: Deprecated. The client to use for the request.

        Returns:
            A list of validation sessions in the project.

        .. deprecated::
            Passing ``client`` parameter is deprecated. Use
            ``project.validation_sessions()`` directly instead.
        """
        ...

class AnnotationSet:
    """
    The AnnotationSet class represents the collection of annotations for a
    given dataset.  A dataset can have multiple annotation sets, each
    containing annotations for different tasks or purposes.
    """

    @property
    def id(self) -> AnnotationSetID:
        """The ID of the annotation set."""
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(AnnotationSet.id)`` instead. This property will be
            removed in a future version.
        """
        ...

    @property
    def dataset_id(self) -> Optional[DatasetID]:
        """
        The ID of the dataset that the annotation set belongs to.

        ``None`` if this annotation set was fetched via a tag-scoped query
        where the server omitted ``dataset_id`` and no backfill was
        available.
        """
        ...

    @property
    def name(self) -> str:
        """The name of the annotation set."""
        ...

    @property
    def description(self) -> str:
        """The description of the annotation set."""
        ...

    @property
    def created(self) -> Optional[datetime]:
        """
        The creation date of the annotation set.

        ``None`` if this annotation set was fetched via a tag-scoped query
        (the server's tag snapshot does not retain a creation timestamp).
        """
        ...

    def annotations(
        self,
        groups: List[str] = [],
        annotation_types: List[AnnotationType] = [],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> List[Annotation]:
        """
        Get annotations for this annotation set.

        Args:
            groups: List of dataset groups (train, val, test).
            annotation_types: List of annotation types to filter.
            progress: Optional progress callback. Supports two signatures:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to query data at that
                point in time. Defaults to the current (latest) state.

        Progress:
            Reports progress with status=None as samples
            are fetched and processed for their annotations.
            Progress unit is samples processed (not
            individual annotations).

        Returns:
            List[Annotation]: Annotations in this set.

        Raises:
            TypeError: If annotation set has no client reference.

        Example:
            >>> annotations = annotation_set.annotations(groups=["train"])
            >>> annotations_v1 = annotation_set.annotations(version="v1.0")
        """
        ...

    def delete(self) -> None:
        """
        Delete this annotation set.

        Requires an embedded client reference (annotation sets returned by
        the client methods automatically have one).

        Raises:
            TypeError: If annotation set has no client reference.
                Use ``client.delete_annotation_set(annotation_set.id)``
                instead.

        Example:
            >>> annotation_set.delete()
        """
        ...

class Label:
    """
    Representation of a label in EdgeFirst Studio.  Labels are used to identify
    annotations in a dataset.
    """

    @property
    def id(self) -> int:
        """The ID of the label."""
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Label.id)`` instead. This property will be removed
            in a future version.
        """
        ...

    @property
    def name(self) -> str:
        """The name of the label."""
        ...

    @property
    def index(self) -> int:
        """The index of the label."""
        ...

    @property
    def dataset_id(self) -> Optional[DatasetID]:
        """
        The ID of the dataset that the label belongs to.

        ``None`` if this label was fetched via a tag-scoped query where the
        server omitted ``dataset_id`` and no backfill was available.
        """
        ...

    @property
    def color(self) -> Optional[int]:
        """
        The label's display color as a packed RGB integer, if the server
        returned one. Populated on both HEAD and tag-scoped reads.
        """
        ...

    def remove(self, client: Client) -> None:
        """Remove the label from the dataset."""
        ...

    def set_name(self, client: Client, name: str) -> None:
        """Set the name of the label."""
        ...

    def set_index(self, client: Client, index: int) -> None:
        """Set the index of the label."""
        ...

class Group:
    """
    A dataset group for organizing samples into logical subsets.

    Groups partition samples within a dataset for purposes such as
    training, validation, and testing. Common group names include
    "train", "val", and "test", following conventions from datasets
    like COCO and ImageNet.

    Each sample can belong to at most one group. Groups are managed
    at the dataset level and can be created, listed, and assigned to
    samples through the Client.

    Attributes:
        id: The unique numeric identifier for this group.
        name: The human-readable name of the group.

    Examples:
        List and inspect groups:

        >>> groups = client.groups(dataset_id)
        >>> for group in groups:
        ...     print(f"{group.name}: {group.id}")
        train: 1
        val: 2
        test: 3

        Filter samples by group:

        >>> train_group = next(g for g in groups if g.name == "train")
        >>> train_samples = client.samples(dataset_id, group_id=train_group.id)

    See Also:
        Client.groups: List all groups for a dataset.
        Client.get_or_create_group: Create or retrieve a group by name.
        Client.set_sample_group_id: Assign a sample to a group.
    """

    @property
    def id(self) -> int:
        """
        The unique numeric identifier for this group.

        This ID is used when assigning samples to groups via
        :meth:`Client.set_sample_group_id`.

        Returns:
            int: The group's unique identifier.
        """
        ...

    @property
    def name(self) -> str:
        """
        The human-readable name of the group.

        Common names include "train", "val", and "test". Group names are
        unique within a dataset.

        Returns:
            str: The group name (e.g., "train", "val", "test").
        """
        ...

class GroupCount:
    """
    Image and sequence counts for one group in a :class:`GroupSummary`.

    Attributes:
        id: The group ID.
        name: The group name.
        images: Number of images assigned to the group.
        sequences: Number of distinct sequences with at least one image in
            the group.
    """

    @property
    def id(self) -> int: ...
    @property
    def name(self) -> str: ...
    @property
    def images(self) -> int: ...
    @property
    def sequences(self) -> int: ...

class GroupSummary:
    """
    Group membership counts for a dataset.

    Attributes:
        total: Total number of images in the dataset.
        ungrouped: Number of images that belong to no group.
        groups: Counts for each group in the dataset.
        mixed_sequences: Number of sequences whose images are spread over
            more than one group.

    See Also:
        Client.group_summary: Retrieve the summary for a dataset.
    """

    @property
    def total(self) -> int: ...
    @property
    def ungrouped(self) -> int: ...
    @property
    def groups(self) -> List[GroupCount]: ...
    @property
    def mixed_sequences(self) -> int: ...

class SplitGroupResult:
    """
    The outcome of a split for one target group.

    Attributes:
        id: The group ID, or None if the group does not exist (a dry run, or
            a split that moved no image at all).
        name: The group name.
        created: Whether the call created the group.
        target_percent: The requested share, in percent of the split samples.
        achieved_percent: The share actually achieved, in percent.
        images: Number of images assigned to the group by the split.
        sequences: Number of sequences assigned to the group by the split.
    """

    @property
    def id(self) -> Optional[int]: ...
    @property
    def name(self) -> str: ...
    @property
    def created(self) -> bool: ...
    @property
    def target_percent(self) -> float: ...
    @property
    def achieved_percent(self) -> float: ...
    @property
    def images(self) -> int: ...
    @property
    def sequences(self) -> int: ...

class SplitReport:
    """
    The result of :meth:`Client.split_groups`.

    Attributes:
        seed: The seed used; pass it back to reproduce the same assignment.
        scope: The scope the server applied.
        groups: Target groups in request order, followed by any non-target
            group that ungrouped frames joined.
        ungrouped: Number of images left without a group.
        skipped_mixed_sequences: Number of sequences skipped because their
            images already span several groups.
    """

    @property
    def seed(self) -> str: ...
    @property
    def scope(self) -> str: ...
    @property
    def groups(self) -> List[SplitGroupResult]: ...
    @property
    def ungrouped(self) -> int: ...
    @property
    def skipped_mixed_sequences(self) -> int: ...

class Tag:
    """
    A legacy free-form tag on a dataset (`tags.list_dataset`).

    Unrelated to dataset version tags — see `VersionTag` for the
    dataset-versioning tag feature.
    """

    @property
    def id(self) -> int:
        """The tag's unique identifier (creation-ordered)."""
        ...

    @property
    def name(self) -> str:
        """The tag name."""
        ...

    @property
    def dataset_id(self) -> int:
        """The dataset this tag belongs to."""
        ...

class UsageSummary:
    """Billing usage summary for an organization."""

    @property
    def credits(self) -> float:
        """The organization's available credits."""
        ...

    @property
    def funds(self) -> float:
        """The organization's available funds."""
        ...

    @property
    def total(self) -> float:
        """Total spendable balance (credits + funds)."""
        ...

class RecycleBinItem:
    """
    An item in the recycle bin, from :py:meth:`Client.recycle_bin`.

    Deleted items count against the organization's quota until they are
    purged with :py:meth:`Client.purge_recycle_bin`.
    """

    @property
    def id(self) -> str:
        """The item's prefixed ID, such as ``"ds-1a"`` or ``"p-2"``."""
        ...

    @property
    def name(self) -> str:
        """
        The item's name. Validation sessions have no name, so this is
        their description.
        """
        ...

    @property
    def deleted(self) -> datetime:
        """When the item was deleted."""
        ...

class FileType(Enum):
    """
    File types supported in EdgeFirst Studio datasets.

    Represents the different types of sensor data files that can be stored
    and processed in a dataset. EdgeFirst Studio supports various modalities
    including visual images and different forms of LiDAR and radar data.

    Examples:
        >>> # Create file types from strings
        >>> image_type = FileType.Image
        >>> lidar_type = FileType.LidarPcd

        >>> # Use in dataset operations
        >>> files_by_type = dataset.get_files_by_type(FileType.Image)

    Members:
        Image:
            Standard image files (JPEG, PNG, etc.). A file with extension
            `.image.jpeg` that stores the image.
        LidarPcd:
            LiDAR point cloud data files (.pcd format). A file with extension
            `.lidar.pcd` that stores [x, y, z] Cartesian coordinates from the
            LiDAR sensor.
        LidarDepth:
            LiDAR depth images (.png format). A file with extension
            `.lidar.png` that stores per-pixel depth values captured by the
            LiDAR sensor.
        LidarReflect:
            LiDAR reflectance images (.jpg format). A file with extension
            `.lidar.jpeg` that stores reflectance data from the LiDAR sensor.
        RadarPcd:
            Radar point cloud data files (.pcd format). A file with extension
            `.radar.pcd` that stores [x, y, z] Cartesian coordinates in meters
            from the Radar sensor, along with speed m/s, power, noise, and
            radar cross-section (RCS).
        RadarCube:
            Radar cube data files (.png format). A file with extension
            `.radar.png` that stores a range-doppler radar cube. The cube has
            dimensions: sequence, rx_antenna, range_bins, doppler_bins —
            encoded in a 16-bit PNG.
    """

    Image: "FileType"
    LidarPcd: "FileType"
    LidarDepth: "FileType"
    LidarReflect: "FileType"
    RadarPcd: "FileType"
    RadarCube: "FileType"
    All: "FileType"
    """Download all file types. Not valid for single-file operations."""

class AnnotationType(Enum):
    """
    Annotation types supported for labeling data in EdgeFirst Studio.

    Represents the different types of annotations that can be applied to
    sensor data for machine learning tasks. Each type corresponds to a
    different annotation geometry and use case.

    Examples:
        >>> # Create annotation types
        >>> box_2d = AnnotationType.Box2d
        >>> polygon = AnnotationType.Polygon

        >>> # Use in dataset queries
        >>> annotations = dataset.get_annotations_by_type(AnnotationType.Box2d)

    Members:
        Box2d:   2D bounding boxes for object detection in images
        Box3d:   3D bounding boxes for object detection in 3D space
                 (LiDAR, etc.)
        Polygon: Polygonal segmentation boundaries for
                 semantic/instance segmentation
        Mask:    Pixel-level raster segmentation masks (PNG-encoded)
    """

    Box2d: "AnnotationType"
    Box3d: "AnnotationType"
    Polygon: "AnnotationType"
    Mask: "AnnotationType"

class Dataset:
    """
    A dataset in EdgeFirst Studio containing sensor data and annotations.

    Datasets are collections of multi-modal sensor data (images, LiDAR, radar)
    along with their corresponding annotations (bounding boxes, segmentation
    masks, 3D annotations). Datasets belong to projects and can be used for
    training and validation of machine learning models.

    Features:
        - **Multi-modal Data**: Support for images, LiDAR point clouds, radar
          data
        - **Rich Annotations**: 2D/3D bounding boxes, segmentation masks
        - **Metadata**: Timestamps, sensor configurations, calibration data
        - **Version Control**: Track changes and maintain data lineage
        - **Format Conversion**: Export to popular ML frameworks

    Examples:
        Basic dataset operations:

        >>> # Get dataset information
        >>> dataset = client.dataset("ds-abc123")
        >>> print(f"Dataset: {dataset.name}")
        >>> print(f"Created: {dataset.created}")
        >>> print(f"Description: {dataset.description}")

        >>> # Access dataset contents through client
        >>> samples = client.samples(dataset.id)
        >>> annotations = client.annotation_sets(dataset.id)

        >>> # Manage dataset labels
        >>> dataset.add_label(client, "training")
        >>> labels = dataset.labels(client)

    Note:
        The dataset class represents a dataset in EdgeFirst Studio. A dataset
        is a collection of sensor data such as images, lidar, radar along with
        annotations for bounding boxes, masks, or 3d bounding boxes.
    """

    @property
    def id(self) -> DatasetID:
        """The ID of the dataset."""
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Dataset.id)`` instead. This property will be removed
            in a future version.
        """
        ...

    @property
    def name(self) -> str:
        """The name of the dataset."""
        ...

    @property
    def description(self) -> str:
        """The description of the dataset."""
        ...

    @property
    def created(self) -> datetime:
        """The creation date of the dataset."""
        ...

    @property
    def tag_id(self) -> Optional[int]:
        """
        The ID of this dataset's current version tag, if one has been set
        (via tag creation or restore).
        """
        ...

    @property
    def tag(self) -> str:
        """
        The name of this dataset's current version tag, or an empty string
        if none is set.
        """
        ...

    @property
    def tag_description(self) -> str:
        """
        The description of this dataset's current version tag, or an empty
        string if none is set.
        """
        ...

    @overload
    def labels(self, *, version: Optional[str] = None) -> List[Label]:
        """
        Get labels for this dataset (new API).

        Args:
            version: Optional version tag name to query labels at that
                point in time.

        Returns:
            List[Label]: Labels associated with this dataset.

        Raises:
            TypeError: If dataset has no client reference.

        Example:
            >>> labels = dataset.labels()
            >>> labels_v1 = dataset.labels(version="v1.0")
        """
        ...

    @overload
    def labels(
        self, client: Client, version: Optional[str] = None
    ) -> List[Label]:
        """
        Get labels for this dataset (deprecated API).

        .. deprecated::
            Use ``dataset.labels()`` without the client parameter
            instead. This signature will be removed in v3.0.0.

        Args:
            client: The EdgeFirst client instance.
            version: Optional version tag name.

        Returns:
            List[Label]: Labels associated with this dataset.
        """
        ...

    def labels(
        self, client: Optional[Client] = None, version: Optional[str] = None
    ) -> List[Label]:
        """Get labels for this dataset."""
        ...

    @overload
    def add_label(self, name: str, index: Optional[int] = None) -> None:
        """
        Add a label to the dataset (new API).

        Args:
            name: The name of the label to add.
            index: Optional source-faithful ``label_index`` to assign (e.g.
                COCO ``category_id``). When ``None`` the server assigns the
                next available index.

        Raises:
            TypeError: If dataset has no client reference.
            Error: If the requested index is already held by a different label.

        Example:
            >>> dataset.add_label("person")
            >>> dataset.add_label("car", index=3)
        """
        ...

    @overload
    def add_label(self, client: Client, name: str) -> None:
        """
        Add a label to the dataset (deprecated API).

        .. deprecated::
            Use ``dataset.add_label(name)`` without the client parameter.
            This signature will be removed in v3.0.0.
        """
        ...

    def add_label(
        self,
        name_or_client: Union[str, Client],
        name: Optional[str] = None,
        index: Optional[int] = None,
    ) -> None:
        """Add a label to the dataset."""
        ...

    @overload
    def remove_label(self, name: str) -> None:
        """
        Remove a label from the dataset (new API).

        Args:
            name: The name of the label to remove.

        Raises:
            TypeError: If dataset has no client reference.

        Example:
            >>> dataset.remove_label("person")
        """
        ...

    @overload
    def remove_label(self, client: Client, name: str) -> None:
        """
        Remove a label from the dataset (deprecated API).

        .. deprecated::
            Use ``dataset.remove_label(name)`` without the client parameter.
            This signature will be removed in v3.0.0.
        """
        ...

    def remove_label(
        self, name_or_client: Union[str, Client], name: Optional[str] = None
    ) -> None:
        """Remove a label from the dataset."""
        ...

    def download(
        self,
        output: str = ".",
        groups: List[str] = ...,
        types: List[FileType] = ...,
        flatten: bool = False,
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> None:
        """
        Download dataset files.

        Downloads sample files matching the specified groups and file types.
        This is the recommended method for bulk downloads as it's significantly
        faster than downloading samples individually.

        Args:
            output: Output directory path. Defaults to current directory.
            groups: List of dataset groups (train, val, test, etc.).
            types: List of file types to download.
                Defaults to [FileType.Image].
            flatten: If True, download all files to output root without
                     sequence subdirectories. Sequence frames are named
                     ``{sequence_name}_{frame}.{ext}`` either way.
            progress: Optional progress callback. Supports two signatures:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)

        Progress:
            This operation has two phases with distinct progress reporting:

            1. **Fetching metadata** (status=None): Retrieves
               sample information from the server. Progress
               counts samples fetched.
            2. **Downloading files** (status="Downloading"): Downloads actual
               files to disk. Progress counts samples completed.

            Applications should detect the status change to
            reset their progress bar for the second phase.

        Raises:
            TypeError: If dataset has no client reference.
            RuntimeError: If types includes FileType.Image and a matched
                          sample has a registered image but no fetchable
                          image URL for it (a dataset integrity problem).
                          Samples with no image at all (e.g. lidar-only or
                          radar-only captures) are unaffected.

        Example:
            >>> dataset.download("./data", ["train"], [FileType.Image])
        """
        ...

    def annotation_sets(
        self, version: Optional[str] = None
    ) -> List[AnnotationSet]:
        """
        Get annotation sets for this dataset.

        Args:
            version: Optional version tag name to query annotation sets
                at that point in time.

        Returns:
            List[AnnotationSet]: Annotation sets for this dataset.

        Raises:
            TypeError: If dataset has no client reference.

        Example:
            >>> annotation_sets = dataset.annotation_sets()
            >>> annotation_sets_v1 = dataset.annotation_sets(version="v1.0")
        """
        ...

    def samples(
        self,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        annotation_types: List[AnnotationType] = [],
        groups: List[str] = [],
        types: List[FileType] = [FileType.Image],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> List[Sample]:
        """
        Get samples for this dataset.

        Args:
            annotation_set_id: Optional annotation set filter.
            annotation_types: List of annotation types to filter.
            groups: List of dataset groups (train, val, test).
            types: List of file types. Defaults to [FileType.Image].
            progress: Optional progress callback. Supports two signatures:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to query samples at that
                point in time.

        Progress:
            Reports progress with status=None as samples
            are fetched from the server in paginated batches.
            Progress unit is samples fetched.

        Returns:
            List[Sample]: Samples matching the criteria.

        Raises:
            TypeError: If dataset has no client reference.

        Example:
            >>> samples = dataset.samples(groups=["train"])
            >>> samples_v1 = dataset.samples(version="v1.0")
        """
        ...

    def samples_count(
        self,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        annotation_types: List[AnnotationType] = [],
        groups: List[str] = [],
        types: List[FileType] = [FileType.Image],
        version: Optional[str] = None,
    ) -> SamplesCountResult:
        """
        Get samples count for this dataset.

        Args:
            annotation_set_id: Optional annotation set filter.
            annotation_types: List of annotation types.
            groups: List of dataset groups.
            types: List of file types.
            version: Optional version tag name to query counts at that
                point in time.

        Returns:
            SamplesCountResult: Count information.

        Raises:
            TypeError: If dataset has no client reference.

        Example:
            >>> count = dataset.samples_count(groups=["train"])
            >>> count_v1 = dataset.samples_count(version="v1.0")
        """
        ...

    def create_annotation_set(
        self,
        name: str,
        description: Optional[str] = None,
    ) -> str:
        """
        Create a new annotation set in this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            name: Name for the new annotation set.
            description: Optional description for the annotation set.

        Returns:
            str: The ID of the newly created annotation set
                (e.g., ``"as-abc123"``).

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.create_annotation_set(dataset.id, name)``
                instead.

        Example:
            >>> as_id = dataset.create_annotation_set("my-annotations")
        """
        ...

    def groups(self) -> List[Group]:
        """
        List groups for this dataset.

        Groups organize samples into splits such as ``"train"``, ``"val"``,
        and ``"test"``.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        See :meth:`Client.group_summary` for per-group counts.

        Returns:
            List[Group]: Groups in this dataset.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.groups(dataset.id)`` instead.

        Example:
            >>> for group in dataset.groups():
            ...     print(group.name, group.id)
        """
        ...

    def delete(self) -> None:
        """
        Delete this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.delete_dataset(dataset.id)`` instead.

        Example:
            >>> dataset.delete()
        """
        ...

    def delete_samples(self, sample_ids: List[SampleUID]) -> None:
        """
        Delete one or more samples (images) from this dataset.

        Annotations belonging to the deleted samples are removed
        automatically by the server (cascade delete) — no separate step is
        needed. The underlying RPC is asynchronous on the server: it returns
        once the request is accepted, before the delete has actually
        completed. Callers needing to observe the effect must poll
        ``samples()``/``samples_count()``.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            sample_ids: Sample IDs (image IDs) to delete.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.delete_samples(dataset.id, sample_ids)`` instead.

        Example:
            >>> dataset.delete_samples([sample.id for sample in samples[:2]])
        """
        ...

    def version_tag_create(
        self,
        name: str,
        description: Optional[str] = None,
    ) -> VersionTag:
        """
        Create a new version tag for this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            name: The name for the version tag.
            description: Optional description for the tag.

        Returns:
            VersionTag: The newly created version tag.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_tag_create(dataset.id, ...)`` instead.

        Example:
            >>> tag = dataset.version_tag_create(
            ...     "v1.0", description="Initial release"
            ... )
        """
        ...

    def version_tag_get(self, name: str) -> VersionTag:
        """
        Get a specific version tag by name.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            name: The name of the version tag to retrieve.

        Returns:
            VersionTag: The requested version tag.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_tag_get(dataset.id, ...)`` instead.

        Example:
            >>> tag = dataset.version_tag_get("v1.0")
        """
        ...

    def version_tag_list(self) -> List[VersionTag]:
        """
        List all version tags for this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Returns:
            List[VersionTag]: All version tags for the dataset.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_tag_list(dataset.id)`` instead.

        Example:
            >>> for tag in dataset.version_tag_list():
            ...     print(tag.name, tag.serial)
        """
        ...

    def version_tag_delete(self, name: str) -> str:
        """
        Delete a version tag from this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            name: The name of the version tag to delete.

        Returns:
            str: Confirmation message.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_tag_delete(dataset.id, ...)`` instead.

        Example:
            >>> dataset.version_tag_delete("v1.0")
        """
        ...

    def version_tag_restore(self, name: str) -> RestoreResult:
        """
        Restore this dataset to a specific version tag.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            name: The name of the version tag to restore to.

        Returns:
            RestoreResult: Result of the restore operation.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_tag_restore(dataset.id, ...)`` instead.

        Example:
            >>> result = dataset.version_tag_restore("v1.0")
        """
        ...

    def version_changelog(
        self,
        from_version: Optional[str] = None,
        to_version: Optional[str] = None,
        entity_types: Optional[List[str]] = None,
        limit: Optional[int] = None,
        continue_token: Optional[str] = None,
    ) -> ChangelogResponse:
        """
        Get the changelog for this dataset between two versions.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            from_version: Optional starting version tag name.
            to_version: Optional ending version tag name.
            entity_types: Optional filter for entity types.
            limit: Optional limit on the number of entries.
            continue_token: Optional continuation token for pagination.

        Returns:
            ChangelogResponse: Paginated changelog entries.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_changelog(dataset.id, ...)`` instead.

        Example:
            >>> changelog = dataset.version_changelog(from_version="v1.0")
        """
        ...

    def version_changelog_count(
        self,
        from_version: Optional[str] = None,
        to_version: Optional[str] = None,
        entity_types: Optional[List[str]] = None,
    ) -> int:
        """
        Get the count of changelog entries for this dataset between two
        versions.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Args:
            from_version: Optional starting version tag name.
            to_version: Optional ending version tag name.
            entity_types: Optional filter for entity types.

        Returns:
            int: The number of changelog entries.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_changelog_count(dataset.id, ...)``
                instead.

        Example:
            >>> count = dataset.version_changelog_count(from_version="v1.0")
        """
        ...

    def version_current(self) -> VersionCurrentResponse:
        """
        Get the current version information for this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Returns:
            VersionCurrentResponse: Current version state.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_current(dataset.id)`` instead.

        Example:
            >>> current = dataset.version_current()
        """
        ...

    def version_summary(self) -> DatasetSummary:
        """
        Get the version summary for this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Returns:
            DatasetSummary: Summary metrics for the dataset.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_summary(dataset.id)`` instead.

        Example:
            >>> summary = dataset.version_summary()
        """
        ...

    def version_summary_recalculate(self) -> DatasetSummary:
        """
        Recalculate the version summary for this dataset.

        Requires an embedded client reference (datasets returned by the
        client methods automatically have one).

        Returns:
            DatasetSummary: Recalculated summary metrics.

        Raises:
            TypeError: If dataset has no client reference.
                Use ``client.version_summary_recalculate(dataset.id)`` instead.

        Example:
            >>> summary = dataset.version_summary_recalculate()
        """
        ...

class Box2d:
    """
    The Box2d is a representation of a single 2D bounding box annotation
    which is a pixel-based annotation for the image that is stored in
    EdgeFirst Datasets.  The bounding boxes are normalized to the image
    dimensions (float32 values between 0 and 1).  The width and height of the
    box are provided through the `width` and `height` properties while the
    position of the box can be represented in two ways: either through the
    `left` and `top` properties which represent the top-left corner of
    the box or through the `cx` and `cy` properties which represent the
    center of the box.
    """

    def __init__(
        self, x: float, y: float, width: float, height: float
    ) -> None:
        """
        Create a new bounding box representation given the coordinates
        [xc, yc, width, height] or [xmin, ymin, width, height] of the
        bounding box.  The coordinates should be normalized to
        the image dimensions.

        Args:
            x (float): The normalized x-center or xmin coordinate
                       of the bounding box.
            y (float): The normalized y-center or ymin coordinate
                       of the bounding box.
            width (float): The normalized width of the bounding box.
            height (float): The normalized height of the bounding box.
        """
        ...

    @property
    def width(self) -> float:
        """
        Returns the width of the bounding box. This dimension is
        normalized to the image width.

        Returns:
            float: The width of the bounding box.
        """
        ...

    @property
    def height(self) -> float:
        """
        Returns the height of the bounding box.  This dimension is normalized
        to the image height.

        Returns:
            float: The height of the bounding box.
        """
        ...

    @property
    def left(self) -> float:
        """
        Returns the left coordinate of the bounding box.  This is either
        the x-center or xmin coordinate of the bounding box.

        Returns:
            float: The left coordinate of the bounding box.
        """
        ...

    @property
    def top(self) -> float:
        """
        Returns the y-coordinate of the bounding box.  This is either
        the y-center or ymin coordinate of the bounding box.

        Returns:
            float: The y-coordinate of the bounding box.
        """
        ...

    @property
    def cx(self) -> float:
        """
        Returns the x-center coordinate of the bounding box.  This coordinate
        is normalized to the image width.

        Returns:
            float: The x-center coordinate of the bounding box.
        """
        ...

    @property
    def cy(self) -> float:
        """
        Returns the y-center coordinate of the bounding box.  This coordinate
        is normalized to the image height.

        Returns:
            float: The y-center coordinate of the bounding box.
        """
        ...

class Box3d:
    """
    The Box3d is a representation of a single 3D bounding box annotation
    which is based in meters.  The bounding boxes are float32 values containing
    the fields [x, y, z, width, height, depth].  This follows the convention
    for the Sensor Coordinate Frame where the x-axis is forward, y-axis is
    left, and z-axis is up.
    """

    def __init__(
        self,
        cx: float,
        cy: float,
        cz: float,
        width: float,
        height: float,
        length: float,
    ) -> None:
        """
        Initialize a 3D bounding box with the given position and dimensions.

        Args:
            cx (float): The x-coordinate of the box center (forward).
            cy (float): The y-coordinate of the box center (left).
            cz (float): The z-coordinate of the box center (up).
            width (float): The width of the box along the y-axis.
            height (float): The height of the box along the z-axis.
            length (float): The length of the box along the x-axis.
        """
        ...

    @property
    def width(self) -> float:
        """
        The width of the bounding box along the y-axis.

        Returns:
            float: The width in meters.
        """
        ...

    @property
    def height(self) -> float:
        """
        The height of the bounding box along the z-axis.

        Returns:
            float: The height in meters.
        """
        ...

    @property
    def length(self) -> float:
        """
        The length of the bounding box along the x-axis.

        Returns:
            float: The length in meters.
        """
        ...

    @property
    def cx(self) -> float:
        """
        The x-coordinate of the box center (forward direction).

        Returns:
            float: The x-coordinate in meters.
        """
        ...

    @property
    def cy(self) -> float:
        """
        The y-coordinate of the box center (left direction).

        Returns:
            float: The y-coordinate in meters.
        """
        ...

    @property
    def cz(self) -> float:
        """
        The z-coordinate of the box center (up direction).

        Returns:
            float: The z-coordinate in meters.
        """
        ...

    @property
    def left(self) -> float:
        """
        The left coordinate of the bounding box along the y-axis.

        Returns:
            float: The left coordinate in meters.
        """
        ...

    @property
    def top(self) -> float:
        """
        The top coordinate of the bounding box along the z-axis.

        Returns:
            float: The top coordinate in meters.
        """
        ...

    @property
    def front(self) -> float:
        """
        The front coordinate of the bounding box along the x-axis.

        Returns:
            float: The front coordinate in meters.
        """
        ...

class Polygon:
    """
    Represents a polygonal segmentation annotation.

    A polygon is defined by one or more rings, where each ring is a
    list of (x, y) coordinate tuples normalized to the image dimensions.
    All coordinates are float32 values between 0 and 1.
    """

    def __init__(self, rings: List[List[Tuple[float, float]]]) -> None:
        """
        Initializes a new Polygon from a list of rings.

        Args:
            rings: A list of rings, where each ring is a list of
                   (x, y) float tuples normalized to the image
                   dimensions.
        """
        ...

    @property
    def rings(self) -> List[List[Tuple[float, float]]]:
        """
        Returns the ring data defining the polygon.

        Each ring is a list of (x, y) coordinate tuples, with values
        normalized to the image dimensions.

        Returns:
            List[List[Tuple[float, float]]]: The polygon rings.
        """
        ...

class GpsData:
    """GPS location data for a sample."""

    def __init__(self, lat: float, lon: float) -> None:
        """
        Create GPS metadata from latitude and longitude.

        Raises:
            ValueError: If latitude is outside [-90, 90] or longitude is
                outside [-180, 180], or either value is non-finite.
        """
        ...

    @property
    def lat(self) -> float:
        """Latitude in decimal degrees."""
        ...

    @property
    def lon(self) -> float:
        """Longitude in decimal degrees."""
        ...

class ImuData:
    """
    IMU orientation for a sample, in signed degrees.

    The angles follow ROS REP-103: rotations about the fixed X, Y, and Z
    axes, so ``R = Rz(yaw) · Ry(pitch) · Rx(roll)``. The dataset ``pose``
    column stores them in axis order as ``[roll, pitch, yaw]``.
    """

    def __init__(self, roll: float, pitch: float, yaw: float) -> None:
        """
        Create IMU metadata from roll, pitch, and yaw angles.

        Raises:
            ValueError: If roll/yaw are outside [-180, 180], pitch is outside
                [-90, 90], or any value is non-finite.
        """
        ...

    @property
    def roll(self) -> float:
        """Roll about the X axis in signed degrees (-180 to 180)."""
        ...

    @property
    def pitch(self) -> float:
        """Pitch about the Y axis in signed degrees (-90 to 90)."""
        ...

    @property
    def yaw(self) -> float:
        """Yaw about the Z axis in signed degrees (-180 to 180)."""
        ...

class SampleFile:
    """
    Represents a file associated with a sample (e.g., LiDAR, radar, depth map).

    For uploading samples, create a SampleFile with a type and local filename.
    For downloaded samples, the file will have a type and URL.
    """

    def __init__(self, file_type: str, filename: str) -> None:
        """
        Create a new sample file for upload.

        Args:
            file_type: Type of file (e.g., "image", "lidar", "depth")
            filename: Path to the local file to upload
        """
        ...

    @property
    def file_type(self) -> str:
        """The type of file (e.g., "image", "lidar")."""
        ...

    @property
    def filename(self) -> Optional[str]:
        """Local filename for upload, or None if downloaded."""
        ...

    @property
    def url(self) -> Optional[str]:
        """URL for downloaded files, or None if for upload."""
        ...

class PresignedUrl:
    """
    A presigned URL for uploading a file to S3.

    Returned by populate_samples to indicate where files should be uploaded.
    """

    @property
    def filename(self) -> str:
        """The filename as specified in the sample."""
        ...

    @property
    def key(self) -> str:
        """The S3 key path."""
        ...

    @property
    def url(self) -> str:
        """The presigned URL for uploading (use PUT request)."""
        ...

class SamplesCountResult:
    """
    Result of counting samples in a dataset.

    Contains the total number of samples matching the specified criteria.
    """

    @property
    def total(self) -> int:
        """The total number of samples."""
        ...

class SamplesPopulateResult:
    """
    Result of populating a sample into a dataset.

    Contains the UUID assigned to the sample and presigned URLs
    for uploading associated files.
    """

    @property
    def uuid(self) -> str:
        """The UUID assigned to the sample by the server."""
        ...

    @property
    def urls(self) -> List[PresignedUrl]:
        """Presigned URLs for uploading files associated with this sample."""
        ...

class Annotation:
    """
    Represents a single annotation associated
    with a sample in an EdgeFirst dataset.

    An annotation may include sensor metadata such as
    (name, group, label, etc.) as well as 2D/3D bounding boxes
    and segmentation masks.
    """

    def __init__(self) -> None:
        """Create a new empty annotation."""
        ...

    def set_label(self, label: Optional[str]) -> None:
        """Set the label for this annotation."""
        ...

    def set_object_id(self, object_id: Optional[str]) -> None:
        """Set the object identifier for this annotation."""
        ...

    def set_label_index(self, label_index: Optional[int]) -> None:
        """Set the source-faithful label index for this annotation."""
        ...

    def set_sample_id(self, sample_id: Optional[SampleID]) -> None:
        """Set the sample this annotation belongs to."""
        ...

    def set_name(self, name: Optional[str]) -> None:
        """Set the annotation's name (usually the sample's image filename)."""
        ...

    def set_sequence_name(self, sequence_name: Optional[str]) -> None:
        """Set the sequence name this annotation's sample belongs to."""
        ...

    def set_frame_number(self, frame_number: Optional[int]) -> None:
        """Set the frame number within the annotation's sequence."""
        ...

    def set_category_frequency(
        self, category_frequency: Optional[str]
    ) -> None:
        """Set the category frequency label (e.g. "common", "rare")."""
        ...

    def set_box2d(self, box2d: Optional[Box2d]) -> None:
        """Set the 2D bounding box for this annotation."""
        ...

    def set_box3d(self, box3d: Optional[Box3d]) -> None:
        """Set the 3D bounding box for this annotation."""
        ...

    def set_polygon(self, polygon: Optional[Polygon]) -> None:
        """Set the polygon segmentation for this annotation."""
        ...

    def set_mask(self, mask: Optional[bytes]) -> None:
        """Set the raster mask (PNG bytes) for this annotation."""
        ...

    def set_ignore(self, ignore: Optional[bool]) -> None:
        """Sets the ignore flag (don't-care region) for this annotation."""
        ...

    def set_exclude(self, exclude: Optional[bool]) -> None:
        """Sets the exclude flag (object outside the class set)."""
        ...

    def is_flagged(self) -> bool:
        """
        Whether this annotation is flagged ``ignore`` or ``exclude``.

        Flagged annotations are not uploaded by ``populate_samples``, because
        EdgeFirst Studio does not store these flags yet.
        """
        ...

    def set_iscrowd(self, iscrowd: Optional[bool]) -> None:
        """
        Sets the ignore flag for this annotation.

        .. deprecated:: 2.15.0
            Use :meth:`set_ignore` instead. Calling this emits a
            ``DeprecationWarning``. It will be removed in a future version.
        """
        ...

    def set_box2d_score(self, score: Optional[float]) -> None:
        """Set the 2D bounding box confidence score."""
        ...

    def set_box3d_score(self, score: Optional[float]) -> None:
        """Set the 3D bounding box confidence score."""
        ...

    def set_polygon_score(self, score: Optional[float]) -> None:
        """Set the polygon confidence score."""
        ...

    def set_mask_score(self, score: Optional[float]) -> None:
        """Set the mask confidence score."""
        ...

    @property
    def sample_id(self) -> Optional[SampleID]:
        """
        The ID of the sample this annotation belongs to.

        Returns:
            Optional[SampleID]: The sample ID, or None if not available.
        """
        ...

    @property
    def name(self) -> Optional[str]:
        """
        The name of the annotation instance, if specified.  The name
        is derived from device hostname and the date and time and the
        specific frame from the recording "hostname_date_time_frame".

        Returns:
            Optional[str]: The instance name or None.
        """
        ...

    @property
    def group(self) -> Optional[str]:
        """
        The group this annotation belongs to, if specified.  A group
        can be "train", "val", etc.

        Returns:
            Optional[str]: The group name or None.
        """
        ...

    @property
    def sequence_name(self) -> Optional[str]:
        """
        The sequence name this annotation is part of, if any.  The sequence
        name is derived from the device hostname and the date and time
        of the recording hostname_date_time.

        Returns:
            Optional[str]: The sequence name or None.
        """
        ...

    @property
    def object_id(self) -> Optional[str]:
        """
        A unique identifier for the object associated with this annotation.

        Returns:
            Optional[str]: The object identifier or None.
        """
        ...

    @property
    def label(self) -> Optional[str]:
        """
        The semantic label (e.g., "car", "pedestrian") for this annotation.

        Returns:
            Optional[str]: The label or None.
        """
        ...

    @property
    def label_index(self) -> Optional[int]:
        """
        The index of the label for this annotation.

        Returns:
            Optional[int]: The label index or None.
        """
        ...

    @property
    def frame_number(self) -> Optional[int]:
        """The frame number within the annotation's sequence, if any."""
        ...

    @property
    def category_frequency(self) -> Optional[str]:
        """The category frequency label (e.g. "common", "rare"), if any."""
        ...

    @property
    def truncation(self) -> Optional[int]:
        """
        Source truncation level, stored under ``truncation`` in the
        annotation's ``attributes`` object. VisDrone: 0 none, 1 = 1..50%.

        Assigning a value outside 0..255 raises ``OverflowError``. With
        truncation and occlusion both None the annotation has no
        ``attributes``.

        Returns:
            Optional[int]: The truncation level, or None when unset or when
            the server value is not an integer in 0..255.

        Examples:
            >>> ann = Annotation()
            >>> ann.truncation = 1
            >>> ann.truncation  # Returns: 1
        """
        ...

    @truncation.setter
    def truncation(self, value: Optional[int]) -> None: ...
    @property
    def occlusion(self) -> Optional[int]:
        """
        Source occlusion level, stored under ``occlusion`` in the
        annotation's ``attributes`` object. VisDrone: 0 none, 1 = 1..50%,
        2 > 50%.

        Assigning a value outside 0..255 raises ``OverflowError``.

        Returns:
            Optional[int]: The occlusion level, or None when unset or when
            the server value is not an integer in 0..255.

        Examples:
            >>> ann = Annotation()
            >>> ann.occlusion = 2
            >>> ann.occlusion  # Returns: 2
        """
        ...

    @occlusion.setter
    def occlusion(self, value: Optional[int]) -> None: ...
    @property
    def tracking_id(self) -> Optional[str]:
        """
        The track identifier, independent of ``object_id``. Setting an
        empty string stores None.

        Returns:
            Optional[str]: The track identifier (wire key ``tracking_id``),
            or None when unset, or when the server returns it absent, null,
            empty or not a string. Assign a ``str`` or ``None``; any other
            type raises ``TypeError``.

        Examples:
            >>> ann = Annotation()
            >>> ann.tracking_id = "track-7"
            >>> ann.tracking_id  # Returns: "track-7"
        """
        ...

    @tracking_id.setter
    def tracking_id(self, value: Optional[str]) -> None: ...
    @property
    def box2d(self) -> Optional[Box2d]:
        """
        The 2D bounding box associated with this annotation, if available.

        Returns:
            Optional[Box2d]: The 2D bounding box or None.
        """
        ...

    @property
    def box3d(self) -> Optional[Box3d]:
        """
        The 3D bounding box associated with this annotation, if available.

        Returns:
            Optional[Box3d]: The 3D bounding box or None.
        """
        ...

    @property
    def polygon(self) -> Optional[Polygon]:
        """
        The polygon segmentation associated with this annotation,
        if available.

        Returns:
            Optional[Polygon]: The polygon or None.
        """
        ...

    @property
    def mask(self) -> Optional[bytes]:
        """
        The raster mask as raw PNG bytes, if available.

        Returns:
            Optional[bytes]: PNG-encoded mask data or None.
        """
        ...

    @property
    def mask_offset(self) -> Optional[Tuple[int, int]]:
        """
        The pixel position of the mask's top-left corner on the image.

        Instance masks may cover only a tile of the image; the PNG then
        carries an ``oFFs`` chunk (pixel units) giving the tile's top-left
        ``(x, y)``, which may be negative. Pixels outside the tile are
        background.

        Returns:
            Optional[Tuple[int, int]]: ``(x, y)`` offset, or None when there
            is no mask or the mask has no pixel offset. A mask without an
            offset covers the full image from the origin at its own
            resolution, which may be the image's or a model output's, so do
            not infer image dimensions from it.
        """
        ...

    @property
    def ignore(self) -> Optional[bool]:
        """
        Whether this annotation is a don't-care region that loss and
        evaluation should mask. With a label it applies to that class only;
        without one it applies to every class. Label and label index are
        optional when set.

        Returns:
            Optional[bool]: The ignore flag or None.
        """
        ...

    @ignore.setter
    def ignore(self, value: Optional[bool]) -> None: ...
    @property
    def exclude(self) -> Optional[bool]:
        """
        Whether this annotation is a real object outside the class set:
        trainers leave it out, and a detection matching it is not a false
        positive. Label and label index are optional when set.

        Returns:
            Optional[bool]: The exclude flag or None.
        """
        ...

    @exclude.setter
    def exclude(self, value: Optional[bool]) -> None: ...
    @property
    def iscrowd(self) -> Optional[bool]:
        """
        The ignore flag for this annotation.

        .. deprecated:: 2.15.0
            Use :attr:`ignore` instead. Reading this emits a
            ``DeprecationWarning``. It will be removed in a future version.

        Returns:
            Optional[bool]: The ignore flag or None.
        """
        ...

    @property
    def box2d_score(self) -> Optional[float]:
        """
        Confidence score for the 2D bounding box.

        Returns:
            Optional[float]: The score or None.
        """
        ...

    @property
    def box3d_score(self) -> Optional[float]:
        """
        Confidence score for the 3D bounding box.

        Returns:
            Optional[float]: The score or None.
        """
        ...

    @property
    def polygon_score(self) -> Optional[float]:
        """
        Confidence score for the polygon segmentation.

        Returns:
            Optional[float]: The score or None.
        """
        ...

    @property
    def mask_score(self) -> Optional[float]:
        """
        Confidence score for the raster mask.

        Returns:
            Optional[float]: The score or None.
        """
        ...

class ServerAnnotation:
    """
    A single annotation in server wire format, for use with
    ``Client.add_annotations_bulk``.

    Unlike ``Annotation`` (used with ``populate_samples``), this maps
    directly to the ``annotation.add_bulk`` RPC's expected shape and edits
    an already-uploaded sample in place — it requires an existing
    ``image_id``, not a new one created via upload.

    ``label_id``, ``label_index``, and ``label_name`` are not
    interchangeable: the server's ``annotation.add_bulk`` RPC only
    resolves the label from ``label_id``. Set ``label_id`` to a real
    label ID (e.g. looked up via ``Client.labels``) whenever the
    annotation should carry a label — passing only ``label_name``
    and/or ``label_index`` will silently fail to resolve a label. This
    matches the CLI's ``import-coco --update`` path
    (``edgefirst_client::coco::studio::update_coco_annotations``), which
    always sets ``label_id`` alongside ``label_name``.
    """

    def __init__(
        self,
        annotation_type: str,
        x: float,
        y: float,
        w: float,
        h: float,
        score: Optional[float],
        image_id: int,
        annotation_set_id: int,
        label_id: Optional[int] = None,
        label_index: Optional[int] = None,
        label_name: Optional[str] = None,
        polygon: Optional[str] = None,
        object_reference: Optional[str] = None,
    ) -> None:
        """
        Args:
            annotation_type: "box" for bounding box, "seg" for segmentation.
            x: Bounding box X coordinate (normalized 0-1, left/top origin).
            y: Bounding box Y coordinate (normalized 0-1, left/top origin).
            w: Bounding box width (normalized 0-1).
            h: Bounding box height (normalized 0-1).
            score: Confidence score (0-1), or None for ground truth
                without a score.
            image_id: Image/sample ID in the database.
            annotation_set_id: Annotation set ID.
            label_id: Label ID. This is the only field the server's
                ``annotation.add_bulk`` RPC uses to resolve a label; set it
                (e.g. from ``Client.labels``) whenever the annotation
                should carry a label.
            label_index: Optional source-faithful label index to record
                alongside label_id. Does not itself resolve a label.
            label_name: Optional label name to record alongside label_id.
                Does not itself resolve a label.
            polygon: Polygon data as a JSON string (for segmentation).
            object_reference: Optional object tracking reference.
        """
        ...

class Sample:
    """
    Represents a single data sample in the EdgeFirst dataset.
    A sample includes metadata and associated annotations, and
    can be used to download file content for different sensor modalities.
    """

    def __init__(self) -> None:
        """Create a new empty sample."""
        ...

    def set_image_name(self, image_name: Optional[str]) -> None:
        """Set the image filename for this sample.

        ``populate_samples`` stores the attached image under this name. A
        name without an extension takes the image file's extension; a name
        with a different extension or a path separator is not used, and the
        image keeps its own file name with a warning logged.
        """
        ...

    def set_group(self, group: Optional[str]) -> None:
        """Set the dataset split (train/val/test) for this sample."""
        ...

    def set_sequence_name(self, sequence_name: Optional[str]) -> None:
        """Set the sequence name for this sample.

        Within a dataset the name identifies the sequence: on upload, a
        sample whose sequence name the dataset already has joins that
        sequence.
        """
        ...

    def set_sequence_uuid(self, sequence_uuid: Optional[str]) -> None:
        """Set the unique sequence identifier for this sample.

        When uploading, a sample with a sequence name is given the UUID of
        that sequence in the dataset unless this one is already a sequence
        of the dataset.
        """
        ...

    def set_sequence_description(
        self, sequence_description: Optional[str]
    ) -> None:
        """Set the sequence description for this sample."""
        ...

    def set_frame_number(self, frame_number: Optional[int]) -> None:
        """Set the frame number for this sample."""
        ...

    def set_location(self, location: Optional[GpsData]) -> None:
        """
        Set GPS location metadata for this sample.

        This metadata is uploaded with the sample itself, not stored on
        individual annotations.
        """
        ...

    def set_pose(self, pose: Optional[ImuData]) -> None:
        """
        Set IMU pose metadata for this sample.

        This metadata is uploaded with the sample itself, not stored on
        individual annotations.
        """
        ...

    def add_file(self, file: SampleFile) -> None:
        """Add a file (image, LiDAR, etc.) to this sample."""
        ...

    def add_annotation(self, annotation: Annotation) -> None:
        """Add an annotation to this sample."""
        ...

    @property
    def id(self) -> Optional[SampleID]:
        """
        Returns the unique identifier of the sample.

        Returns:
            Optional[SampleID]: The sample ID, or None if not set.
        """
        ...

    @property
    def uid(self) -> Optional[str]:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Sample.id)`` if id is not None. This property will be
            removed in a future version.

        Returns:
            Optional[str]: The UID, or None if not set.
        """
        ...

    @property
    def name(self) -> Optional[str]:
        """
        Returns the name of the sample.

        Returns:
            Optional[str]: The sample name, or None if not set.
        """
        ...

    @property
    def group(self) -> Optional[str]:
        """
        Returns the group name of the sample, if any.

        Returns:
            Optional[str]: The group name or None.
        """
        ...

    @property
    def sequence_name(self) -> Optional[str]:
        """
        Returns the sequence name to which this sample belongs, if any.

        Returns:
            Optional[str]: The sequence name or None.
        """
        ...

    @property
    def sequence_uuid(self) -> Optional[str]:
        """
        Returns the UUID of the sequence to which this sample belongs, if any.

        Returns:
            Optional[str]: The sequence UUID or None.
        """
        ...

    @property
    def sequence_description(self) -> Optional[str]:
        """
        Returns the description of the sequence to which this sample
        belongs, if any.

        Returns:
            Optional[str]: The sequence description or None.
        """
        ...

    @property
    def frame_number(self) -> Optional[int]:
        """
        Returns the frame number of this sample within its sequence, if any.

        Returns:
            Optional[int]: The frame number or None.
        """
        ...

    @property
    def uuid(self) -> Optional[str]:
        """
        Returns the UUID of this sample.

        Returns:
            Optional[str]: The sample UUID or None.
        """
        ...

    @property
    def image_name(self) -> Optional[str]:
        """
        Returns the image filename for this sample.

        Returns:
            Optional[str]: The image filename or None.
        """
        ...

    @property
    def image_url(self) -> Optional[str]:
        """
        Returns the URL of the image for this sample.

        Returns:
            Optional[str]: The image URL or None.
        """
        ...

    @property
    def width(self) -> Optional[int]:
        """
        Returns the width of the image in pixels.

        Returns:
            Optional[int]: The image width or None.
        """
        ...

    @property
    def height(self) -> Optional[int]:
        """
        Returns the height of the image in pixels.

        Returns:
            Optional[int]: The image height or None.
        """
        ...

    @property
    def date(self) -> Optional[str]:
        """
        Returns the timestamp when this sample was captured, in RFC3339 format.

        Returns:
            Optional[str]: The timestamp as an ISO 8601 string or None.
        """
        ...

    @property
    def source(self) -> Optional[str]:
        """
        Returns the source identifier for this sample.

        Returns:
            Optional[str]: The source identifier or None.
        """
        ...

    @property
    def location(self) -> Optional[GpsData]:
        """
        Returns GPS location metadata for this sample, if available.

        Returns:
            Optional[GpsData]: Sample GPS metadata or None.
        """
        ...

    @property
    def pose(self) -> Optional[ImuData]:
        """
        Returns IMU pose metadata for this sample, if available.

        Returns:
            Optional[ImuData]: Sample IMU metadata or None.
        """
        ...

    @property
    def files(self) -> List[SampleFile]:
        """
        Returns the list of files associated with this sample.

        Returns:
            List[SampleFile]: A list of sample file objects.
        """
        ...

    @property
    def annotations(self) -> List[Annotation]:
        """
        Returns the list of annotations associated with this sample.

        Returns:
            List[Annotation]: A list of annotation objects.
        """
        ...

    @property
    def timing(self) -> Optional[Dict[str, Optional[int]]]:
        """
        Pipeline timing measurements in nanoseconds, if available.

        Returns a dict with keys ``load``, ``preprocess``,
        ``inference``, ``decode``, each ``Optional[int]``.

        Returns:
            Optional[Dict[str, Optional[int]]]: Timing dict or None.
        """
        ...

    def download(
        self,
        file_type_or_client: Optional[Union[FileType, Client]] = None,
        file_type: Optional[FileType] = None,
    ) -> Optional[bytes]:
        """
        Download sample file data.

        Downloads a file associated with this sample. For downloading many
        samples, use ``dataset.download()`` or ``client.download_dataset()``
        which downloads in bulk and is significantly faster.

        New API (v2.6.0+):
            >>> data = sample.download()  # Uses embedded client reference
            >>> lidar = sample.download(file_type=FileType.LidarPcd)

        Deprecated API:
            >>> data = sample.download(client)  # Passing client explicitly

        Args:
            file_type_or_client: Deprecated client, or a file type when used as
                                 the first positional argument.
            file_type: Type of file to download. Defaults to FileType.Image.
                       Other options: LidarPcd, LidarDepth, LidarReflect,
                       RadarPcd, RadarCube.

        Returns:
            Optional[bytes]: The file data, or None if no file exists for the
                             requested type -- including a sample with no
                             image at all (e.g. a lidar-only or radar-only
                             capture). For FileType.Image specifically, a
                             sample whose record has a registered image but
                             no fetchable URL for it is a dataset integrity
                             problem rather than an absent optional file, so
                             that case raises instead of returning None (see
                             Raises).

        Raises:
            TypeError: If sample has no client reference and client is not
                       provided.
            RuntimeError: If file_type is FileType.Image and the sample has
                          a registered image (an image name is present) but
                          no fetchable image URL for it (missing, empty, or
                          malformed).

        .. deprecated::
            Passing ``client`` parameter is deprecated since v2.6.0.
            Use ``sample.download(file_type=...)`` instead.
        """
        ...

    def assign_group(self, group_id: int) -> None:
        """
        Assign this sample to a server-side group.

        Groups organize samples into splits such as ``"train"``, ``"val"``,
        and ``"test"``. Use :meth:`Dataset.groups` to list available groups,
        or :meth:`Client.get_or_create_group` to create one.

        Requires an embedded client reference (samples returned by the client
        methods automatically have one).

        To assign many samples at once, or to unassign, use
        :meth:`Client.set_samples_group`.

        Note:
            This updates the group assignment on the server. To set the
            local in-memory group name when building new samples, use
            :meth:`set_group` instead.

        Args:
            group_id: Numeric group ID returned by :meth:`Dataset.groups`,
                :meth:`Client.groups`, or :meth:`Client.get_or_create_group`.

        Raises:
            TypeError: If sample has no client reference or no ID.
                Use ``client.set_sample_group_id(sample.id, group_id)``
                instead.

        Example:
            >>> groups = client.groups(dataset_id)
            >>> train_group = next(g for g in groups if g.name == "train")
            >>> sample.assign_group(train_group.id)
        """
        ...

class Experiment:
    """
    Represents an experiment in EdgeFirst Studio which are used to organize
    training and validation sessions.
    """

    @property
    def id(self) -> ExperimentID:
        """
        Returns the unique identifier of the experiment.

        Returns:
            ID: The experiment ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Experiment.id)`` instead. This property will be
            removed in a future version.
        """
        ...

    @property
    def name(self) -> str:
        """
        Returns the name of the experiment.

        Returns:
            str: The experiment name.
        """
        ...

    @property
    def description(self) -> Optional[str]:
        """
        Returns the description of the experiment, if any.

        Returns:
            Optional[str]: The experiment description or None.
        """
        ...

    def training_sessions(
        self, name: Optional[str] = None
    ) -> List[TrainingSession]:
        """
        Get training sessions for this experiment.

        Args:
            name: Optional filter by name.

        Returns:
            List[TrainingSession]: Training sessions in this experiment.

        Raises:
            TypeError: If experiment has no client reference.

        Example:
            >>> sessions = experiment.training_sessions()
        """
        ...

class Task:
    """
    Represents an EdgeFirst Studio Cloud Task.  A task could be a docker
    instance or an EC2 instance or similar.
    """

    @property
    def id(self) -> TaskID:
        """
        Returns the unique identifier of the Docker task.

        Returns:
            TaskID: The Docker task ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(Task.id)`` instead. This property will be removed
            in a future version.
        """
        ...

    @property
    def name(self) -> str:
        """
        Returns the name of the Docker task.

        Returns:
            str: The Docker task name.
        """
        ...

    @property
    def status(self) -> str:
        """
        Returns the status of the Docker task.

        Returns:
            str: The Docker task status.
        """
        ...

    @property
    def workflow(self) -> str:
        """
        Returns the task workflow which could be trainer or validation
        workflows.

        Returns:
            str: The task workflow.
        """
        ...

    @property
    def manager(self) -> str:
        """
        Returns the manager type for the task.  The manager could be cloud,
        user, or kubernetes.

        Returns:
            str: The task manager type.
        """
        ...

    @property
    def instance(self) -> str:
        """
        Returns the instance type for the task.  The instance type depends on
        the manager, for cloud manager it is the AWS EC2 instance type.

        Returns:
            str: The task instance type.
        """
        ...

    @property
    def created(self) -> datetime:
        """
        Returns the creation date of the Docker task.

        Returns:
            datetime: The Docker task creation date.
        """
        ...

class Stage:
    """
    Represents a stage in the task.
    """

    @property
    def task_id(self) -> TaskID:
        """
        Returns the ID of the task associated with this stage.

        Returns:
            ID: The task ID.
        """
        ...

    @property
    def stage_id(self) -> str:
        """
        Returns the ID of the stage.

        Returns:
            str: The stage ID.
        """
        ...

    @property
    def status(self) -> Optional[str]:
        """
        Returns the status of the stage.

        Returns:
            str: The stage status.
        """
        ...

    @property
    def description(self) -> Optional[str]:
        """
        Returns the description of the stage, if any.

        Returns:
            Optional[str]: The stage description or None.
        """
        ...

    @property
    def message(self) -> Optional[str]:
        """
        Returns the message associated with the stage, if any.

        Returns:
            Optional[str]: The stage message or None.
        """
        ...

    @property
    def percentage(self) -> int:
        """
        Returns the completion percentage of the stage.

        Returns:
            int: The stage completion percentage as an integer, each step
                 representing 1% of the total.
        """
        ...

class TaskInfo:
    """
    The TaskInfo class provides detailed information about a specific task such
    as its status and progress.
    """

    @property
    def id(self) -> TaskID:
        """
        Returns the unique identifier of the task.

        Returns:
            TaskID: The task ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        Returns the unique string identifier for the task.

        .. deprecated::
            Use ``str(TaskInfo.id)`` instead. This property will be
            removed in a future version.

        Returns:
            str: The task UID.
        """
        ...

    @property
    def project_id(self) -> ProjectID:
        """
        Returns the ID of the project associated with the task.

        Returns:
            ProjectID: The project ID.
        """
        ...

    @property
    def description(self) -> str:
        """
        Returns the description of the task, if any.

        Returns:
            Optional[str]: The task description or None.
        """
        ...

    @property
    def status(self) -> str:
        """
        Returns the status of the task.

        Returns:
            str: The task status.
        """
        ...

    @property
    def message(self) -> Optional[str]:
        """
        Returns the task-level message reported by the server, if any.

        Returns:
            Optional[str]: The task message or None.
        """
        ...

    @property
    def error_messages(self) -> List[str]:
        """
        Returns the error messages the task reported.

        Returns:
            List[str]: The error messages; empty when none.
        """
        ...

    @property
    def stages(self) -> Dict[str, Stage]:
        """
        Returns the stages of the task.

        Returns:
            Dict[str, Stage]: A dictionary of stage names to Stage objects.
        """
        ...

    @property
    def created(self) -> datetime:
        """
        Returns the creation date of the task.

        Returns:
            datetime: The task creation date.
        """
        ...

    @property
    def completed(self) -> datetime:
        """
        Returns the completion date of the task, if any.

        Returns:
            datetime: The task completion date or None.
        """
        ...

    def set_status(self, client: Client, status: str) -> None:
        """
        Sets the status of the task.

        Args:
            client (Client): The EdgeFirst client.
            status (str): The new status for the task.
        """
        ...

    def set_stages(
        self, client: Client, stages: List[Tuple[str, str]]
    ) -> None:
        """
        Sets the stages of the task.

        Args:
            client (Client): The EdgeFirst client.
            stages (List[Tuple[str, str]]): A list of tuples containing stage
                                            names and descriptions.
        """

    def update_stage(
        self,
        client: Client,
        stage: str,
        status: str,
        message: str,
        percentage: int,
    ) -> None:
        """
        Updates a specific stage of the task.

        Args:
            client (Client): The EdgeFirst client.
            stage (str): The name of the stage to update.
            status (str): The new status for the stage.
            message (str): A message associated with the stage.
            percentage (int): The completion percentage of the stage.
        """
        ...

    def data_list(self, client: Client) -> TaskDataList:
        """
        List data artefacts (non-chart files) attached to this task.

        Args:
            client (Client): The authenticated EdgeFirst client.

        Returns:
            TaskDataList: Data artefacts keyed by folder name.

        Raises:
            RuntimeError: If the request fails.
        """
        ...

    def upload_data(
        self,
        client: Client,
        path: Union[str, Path],
        folder: Optional[str] = None,
        progress: Optional[Callable[..., None]] = None,
    ) -> None:
        """
        Upload a data file to this task.

        Args:
            client (Client): The authenticated EdgeFirst client.
            path (Union[str, Path]): Local file path to upload.
            folder (Optional[str]): Optional logical subdirectory under the
                task data root.
            progress (Optional[Callable]): Optional progress callback. Supports
                two signatures:

                - ``callback(current, total)`` — basic progress
                - ``callback(current, total, status)`` — with status message

                ``total`` equals the file size in bytes; ``current`` tracks
                bytes sent. ``status`` is always ``None`` for uploads.

        Raises:
            RuntimeError: If the upload fails.
        """
        ...

    def download_data(
        self,
        client: Client,
        file: str,
        output_path: Union[str, Path],
        folder: Optional[str] = None,
        progress: Optional[Callable[..., None]] = None,
    ) -> None:
        """
        Download a data file from this task to a local path.

        Args:
            client (Client): The authenticated EdgeFirst client.
            file (str): Filename to download.
            output_path (Union[str, Path]): Local path to write the
                downloaded file.
            folder (Optional[str]): Optional logical subdirectory under the
                task data root.
            progress (Optional[Callable]): Optional progress callback. Supports
                two signatures:

                - ``callback(current, total)`` — basic progress
                - ``callback(current, total, status)`` — with status message

        Raises:
            RuntimeError: If the download fails.
        """
        ...

    def add_chart(
        self,
        client: Client,
        group: str,
        name: str,
        data: Parameter,
        params: Optional[Parameter] = None,
    ) -> None:
        """
        Add (or overwrite) a chart under ``(group, name)`` for this task.

        Args:
            client (Client): The authenticated EdgeFirst client.
            group (str): Chart group name (non-empty).
            name (str): Chart name within the group (non-empty).
            data (Parameter): Chart body as a ``Parameter`` (arbitrary JSON).
            params (Optional[Parameter]): Optional chart-rendering parameters.

        Raises:
            RuntimeError: If the request fails or group/name are empty.
        """
        ...

    def list_charts(
        self,
        client: Client,
        group: Optional[str] = None,
    ) -> TaskDataList:
        """
        List charts attached to this task, optionally filtered to a group.

        Args:
            client (Client): The authenticated EdgeFirst client.
            group (Optional[str]): Optional group name to filter charts.

        Returns:
            TaskDataList: Charts keyed by group name.

        Raises:
            RuntimeError: If the request fails.
        """
        ...

    def get_chart(self, client: Client, group: str, name: str) -> Parameter:
        """
        Fetch the raw chart body for ``(group, name)`` on this task.

        Args:
            client (Client): The authenticated EdgeFirst client.
            group (str): Chart group name (non-empty).
            name (str): Chart name within the group (non-empty).

        Returns:
            Parameter: The deserialized chart JSON.

        Raises:
            RuntimeError: If the request fails or group/name are empty.
        """
        ...

class DatasetParams:
    """
    Represents the parameters for a dataset used in a training session.
    """

    @property
    def dataset_id(self) -> DatasetID:
        """
        Returns the ID of the dataset associated with these parameters.

        Returns:
            DatasetID: The dataset ID.
        """
        ...

    @property
    def annotation_set_id(self) -> AnnotationSetID:
        """
        Returns the ID of the annotation set associated with these parameters.

        Returns:
            AnnotationSetID: The annotation set ID.
        """
        ...

    @property
    def train_group(self) -> str:
        """
        Returns the name of the selected training group.

        Returns:
            str: The training group name.
        """
        ...

    @property
    def val_group(self) -> str:
        """
        Returns the name of the selected validation group.

        Returns:
            str: The validation group name.
        """
        ...

class Artifact:
    """
    Represents an artifact produced by a training session.
    """

    @property
    def name(self) -> str:
        """
        Returns the name of the artifact.

        Returns:
            str: The artifact name.
        """
        ...

    @property
    def model_type(self) -> str:
        """
        Returns the type of the model used in the artifact.

        Returns:
            str: The model type.
        """
        ...

class TaskDataList:
    """
    List of data and chart artefacts attached to a task.

    The ``data`` map encodes the folder layout: keys are folder names, values
    are filenames within that folder.

    Note: validation sessions use a flat ``list[str]`` of relative paths
    (returned by :meth:`ValidationSession.data_list`), not this type.
    """

    @property
    def server(self) -> str:
        """
        The server hostname for the underlying storage.

        Returns:
            str: The storage server hostname.
        """
        ...

    @property
    def organization_uid(self) -> str:
        """
        Owning organization identifier (e.g. ``'org-abc123'``).

        Returns:
            str: The organization UID.
        """
        ...

    @property
    def traces(self) -> List[str]:
        """
        Trace files surfaced from the ``trace`` folder.

        Returns:
            List[str]: List of trace filenames.
        """
        ...

    @property
    def data(self) -> Dict[str, List[str]]:
        """
        Folder -> filename map of artefacts.

        Returns:
            Dict[str, List[str]]: Map of folder names to lists of filenames.
        """
        ...

class Job:
    """
    A job (app run) entry returned by ``Client.job_run`` and ``Client.jobs``.

    The ``task_id`` field links back to the underlying task that can be polled
    via ``Client.task_info``.

    Note:
        The ``launch`` timestamp present on the underlying Rust ``Job`` struct
        is not exposed in the Python bindings. Use ``state`` to distinguish
        completed runs.
    """

    @property
    def code(self) -> str:
        """
        App code (e.g. ``"edgefirst-validator:2.9.5"``).

        Returns:
            str: The app code.
        """
        ...

    @property
    def title(self) -> str:
        """
        Display title from the app definition.

        Returns:
            str: The job title.
        """
        ...

    @property
    def job_name(self) -> str:
        """
        User-supplied job label provided at ``job_run`` time.

        Returns:
            str: The job name.
        """
        ...

    @property
    def job_id(self) -> str:
        """
        Cloud-batch job identifier (e.g. AWS Batch job ID). Opaque string.

        Returns:
            str: The batch job identifier.
        """
        ...

    @property
    def state(self) -> str:
        """
        Cloud-batch state (e.g. ``"RUNNING"``, ``"SUCCEEDED"``, ``"FAILED"``).

        Returns:
            str: The current job state.
        """
        ...

    def task_id(self) -> TaskID:
        """
        Returns the ``TaskID`` corresponding to this job.

        Use with ``Client.task_info`` to fetch the underlying task details.

        Returns:
            TaskID: The task ID linked to this job.
        """
        ...

class TrainingSession:
    """
    A training session for a specific experiment, this represents the
    configuration and state of the training process.
    """

    @property
    def id(self) -> TrainingSessionID:
        """
        Returns the unique identifier of the training session.

        Returns:
            TrainingSessionID: The training session ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        The unique string identifier for the object.

        .. deprecated::
            Use ``str(TrainingSession.id)`` instead. This property will
            be removed in a future version.
        """
        ...

    @property
    def experiment_id(self) -> ExperimentID:
        """
        Returns the ID of the experiment associated with this training session.

        Returns:
            ExperimentID: The experiment ID.
        """
        ...

    @property
    def name(self) -> str:
        """
        Returns the name of the training session.

        Returns:
            str: The training session name.
        """
        ...

    @property
    def description(self) -> Optional[str]:
        """
        Returns the description of the training session, if any.

        Returns:
            Optional[str]: The training session description or None.
        """
        ...

    @property
    def model(self) -> str:
        """
        Returns the model used in the training session.

        Returns:
            str: The model implementation name.
        """
        ...

    @property
    def task(self) -> Task:
        """
        Returns the Docker task associated with the training session.

        Returns:
            Task: The Docker task object.
        """
        ...

    @property
    def model_params(self) -> Dict[str, Parameter]:
        """
        Returns the model parameters used in the training session.

        Returns:
            Dict[str, Parameter]: The model parameters.
        """
        ...

    @property
    def dataset_params(self) -> DatasetParams:
        """
        Returns the dataset parameters used in the training session.

        Returns:
            DatasetParams: The dataset parameters object.
        """
        ...

    def metrics(self, client: Optional[Client] = None) -> Dict[str, Parameter]:
        """
        Returns the metrics associated with the training session.

        New API (v2.6.0+): Uses embedded client reference.
        Deprecated API: Pass client explicitly.

        Args:
            client (Optional[Client]): The EdgeFirst client. Deprecated - omit
                                       to use the embedded client reference.

        Returns:
            Dict[str, Parameter]: The training session metrics.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.metrics()`` instead.
        """
        ...

    def set_metrics(
        self,
        metrics_or_client: Union[Dict[str, Parameter], Client],
        metrics: Optional[Dict[str, Parameter]] = None,
    ) -> None:
        """
        Sets the metrics for the training session.

        New API (v2.6.0+): ``session.set_metrics(metrics)``
        Deprecated API: ``session.set_metrics(client, metrics)``

        Args:
            metrics_or_client: Either a metrics dict (new API) or Client
                (deprecated).
            metrics: The metrics dict when using deprecated API.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.set_metrics(metrics)`` instead.
        """
        ...

    def artifacts(self, client: Optional[Client] = None) -> List[Artifact]:
        """
        Returns a list of artifacts produced by the training session.

        New API (v2.6.0+): Uses embedded client reference.
        Deprecated API: Pass client explicitly.

        Args:
            client (Optional[Client]): The EdgeFirst client. Deprecated - omit
                                       to use the embedded client reference.

        Returns:
            List[Artifact]: A list of artifacts.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.artifacts()`` instead.
        """
        ...

    def upload_artifact(
        self,
        filename_or_client: Union[str, Client],
        filename_or_path: Optional[Union[str, Path]] = None,
        path: Optional[Union[str, Path]] = None,
    ) -> None:
        """
        Uploads an artifact file to the training session.

        New API (v2.6.0+): ``session.upload_artifact(filename, path)``
        Deprecated API: ``session.upload_artifact(client, filename, path)``

        Args:
            filename_or_client: Either filename (new API) or Client
                (deprecated).
            filename_or_path: Either path (new API) or filename (deprecated).
            path: Local path to the artifact file (deprecated API only).

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.upload_artifact(filename, path)`` instead.
        """
        ...

    def download_artifact(
        self,
        filename_or_client: Union[str, Client],
        filename: Optional[str] = None,
    ) -> bytes:
        """
        Downloads the specified artifact file from the training session.

        New API (v2.6.0+): ``session.download_artifact(filename)``
        Deprecated API: ``session.download_artifact(client, filename)``

        Args:
            filename_or_client: Either filename (new API) or Client
                (deprecated).
            filename: The filename when using deprecated API.

        Returns:
            bytes: The raw file data as bytes.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.download_artifact(filename)`` instead.
        """
        ...

    def upload_checkpoint(
        self,
        filename_or_client: Union[str, Client],
        filename_or_path: Optional[Union[str, Path]] = None,
        path: Optional[Union[str, Path]] = None,
    ) -> None:
        """
        Uploads a checkpoint file to the training session.

        New API (v2.6.0+): ``session.upload_checkpoint(filename, path)``
        Deprecated API: ``session.upload_checkpoint(client, filename, path)``

        Args:
            filename_or_client: Either filename (new API) or Client
                (deprecated).
            filename_or_path: Either path (new API) or filename (deprecated).
            path: Local path to the checkpoint file (deprecated API only).

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.upload_checkpoint(filename, path)`` instead.
        """
        ...

    def download_checkpoint(
        self,
        filename_or_client: Union[str, Client],
        filename: Optional[str] = None,
    ) -> bytes:
        """
        Downloads the specified checkpoint file from the training session.

        New API (v2.6.0+): ``session.download_checkpoint(filename)``
        Deprecated API: ``session.download_checkpoint(client, filename)``

        Args:
            filename_or_client: Either filename (new API) or Client
                (deprecated).
            filename: The filename when using deprecated API.

        Returns:
            bytes: The raw file data as bytes.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.download_checkpoint(filename)`` instead.
        """
        ...

    def upload(
        self,
        files_or_client: Union[List[Tuple[str, Union[str, Path]]], Client],
        files: Optional[List[Tuple[str, Union[str, Path]]]] = None,
    ) -> None:
        """
        Uploads files to the training session.  This can be used to upload
        model weights or other files that are needed for the training session.

        The first element in the files tuple is the target name for the file
        while the second element is the local path to the file.  The target
        name is the path where the file will be stored in the training session.

        Artifacts must be uploaded to `artifacts/*`, checkpoints to
        `checkpoints/*`,  while metrics should be uploaded to `metrics/*`.

        New API (v2.6.0+): ``session.upload(files)``
        Deprecated API: ``session.upload(client, files)``

        Args:
            files_or_client: Either files list (new API) or Client
                (deprecated).
            files: The files list when using deprecated API.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.upload(files)`` instead.
        """
        ...

    def download(
        self,
        filename_or_client: Union[str, Client],
        filename: Optional[str] = None,
    ) -> str:
        """
        Downloads the specified file from the training session.  This function
        requires the target file to only contain valid utf-8 as it is returned
        through a JSON response.  To retrieve binary files use the
        `client.download_artifact` method instead.

        New API (v2.6.0+): ``session.download(filename)``
        Deprecated API: ``session.download(client, filename)``

        Args:
            filename_or_client: Either filename (new API) or Client
                (deprecated).
            filename: The filename when using deprecated API.

        Returns:
            str: The raw file data as a string.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.download(filename)`` instead.
        """
        ...

class NewValidationSession:
    """Result of :py:meth:`Client.start_validation_session`.

    The handle returned when a session is freshly created via
    ``cloud.server.start``. The session_id is what downstream data
    uploads / metrics use and what :py:meth:`Client.
    delete_validation_sessions` consumes in test teardown.
    """

    @property
    def task_id(self) -> TaskID:
        """Backing BackgroundTask row id (acceptable to
        ``task_info`` / ``task_status`` / ``job_stop``)."""
        ...

    @property
    def session_id(self) -> Optional[ValidationSessionID]:
        """Freshly-minted validation session id.

        Optional because the underlying ``cloud.server.start`` endpoint
        also returns non-validation tasks (e.g. trainer). For a
        validation start request this is always populated.
        """
        ...

    def __repr__(self) -> str: ...

class NewTrainingSession:
    """Result of :py:meth:`Client.start_training_session`.

    The handle returned when a training session is freshly created via
    ``cloud.server.start``. The task_id can be polled with
    :py:meth:`Client.task_info`; the session_id is the handle for
    :py:meth:`Client.training_session`,
    :py:meth:`Client.update_training_session` and
    :py:meth:`Client.delete_training_sessions`.
    """

    @property
    def task_id(self) -> TaskID:
        """Backing BackgroundTask row id (acceptable to
        ``task_info`` / ``task_status`` / ``job_stop``)."""
        ...

    @property
    def session_id(self) -> Optional[TrainingSessionID]:
        """Freshly-minted training session id.

        Optional because the underlying ``cloud.server.start`` endpoint
        also returns non-trainer tasks. For a trainer start request
        this is always populated.
        """
        ...

    def __repr__(self) -> str: ...

class TrainerSchemaInfo:
    """Catalog entry describing an available trainer type.

    Returned by :py:meth:`Client.trainer_schemas`. The ``schema_type``
    value is what gets passed to :py:meth:`Client.trainer_schema` and to
    :py:meth:`Client.start_training_session`.
    """

    @property
    def name(self) -> str:
        """Internal trainer name (e.g. ``"modelpack"``)."""
        ...

    @property
    def label(self) -> str:
        """Human-readable label shown in the Studio UI."""
        ...

    @property
    def schema_type(self) -> str:
        """Schema type identifier used for schema lookup and launch."""
        ...

    def __repr__(self) -> str: ...

class SchemaOption:
    """One selectable option of a ``select`` schema field."""

    @property
    def name(self) -> Optional[Parameter]:
        """Option value; may be any JSON scalar (string, number, ...)."""
        ...

    @property
    def label(self) -> Optional[str]:
        """Human-readable label."""
        ...

    @property
    def children(self) -> List[SchemaField]:
        """Nested fields revealed when this option is selected."""
        ...

class App:
    """A Studio app: its identity, listing flags and parameter schema.

    Returned by :py:meth:`Client.apps` and :py:meth:`Client.app`.
    """

    @property
    def name(self) -> str:
        """Unique app name."""
        ...

    @property
    def title(self) -> str:
        """Display title."""
        ...

    @property
    def version(self) -> str:
        """App version string."""
        ...

    @property
    def app_type(self) -> str:
        """App type, for example ``"trainer"``."""
        ...

    @property
    def description(self) -> str:
        """Short description."""
        ...

    @property
    def docs(self) -> str:
        """Documentation URL."""
        ...

    @property
    def author(self) -> str:
        """App author."""
        ...

    @property
    def is_hidden(self) -> bool:
        """Whether the app is hidden from listings."""
        ...

    @property
    def user_launchable(self) -> bool:
        """Whether users may launch the app."""
        ...

    @property
    def schema(self) -> AppSchema:
        """The app's parameter schema."""
        ...

class AppSchema:
    """The parameter schema of an :py:class:`App`."""

    def parameters(self) -> List[AppParameter]:
        """Every settable parameter in schema order, addressed by dotted
        path."""
        ...

class AppParameter:
    """A settable parameter of an app, addressed by its dotted ``path``.

    The ``path`` is the key to use in the ``params`` dict of
    :py:meth:`Client.start_training_session`.
    """

    @property
    def path(self) -> str:
        """Dotted path of the parameter."""
        ...

    @property
    def kind(self) -> str:
        """Input kind as a lowercase string (``"int"``, ``"select"``,
        ...)."""
        ...

    @property
    def label(self) -> Optional[str]:
        """Display label."""
        ...

    @property
    def description(self) -> Optional[str]:
        """Longer description."""
        ...

    @property
    def default(self) -> Optional[Parameter]:
        """Default value applied when the parameter is not set."""
        ...

    @property
    def min(self) -> Optional[float]:
        """Minimum value."""
        ...

    @property
    def max(self) -> Optional[float]:
        """Maximum value."""
        ...

    @property
    def step(self) -> Optional[float]:
        """Step size."""
        ...

    @property
    def options(self) -> List[Parameter]:
        """Option values of a select parameter."""
        ...

    @property
    def multi_select(self) -> bool:
        """Whether several options may be chosen."""
        ...

    @property
    def required(self) -> bool:
        """Whether a value is required."""
        ...

    @property
    def condition(self) -> Optional[Dict[str, Any]]:
        """Condition under which the parameter applies: ``None``,
        ``{"kind": "toggle", "path": ..., "on": ...}`` or
        ``{"kind": "option", "path": ..., "value": ...}``."""
        ...

class TrainingLaunchPlan:
    """A validated training launch returned by
    :py:meth:`Client.preview_training_session`."""

    @property
    def app(self) -> Optional[App]:
        """The app that runs the session; ``None`` for a user-managed
        launch."""
        ...

    @property
    def method(self) -> str:
        """RPC method that submits the launch."""
        ...

    @property
    def request(self) -> Dict[str, Any]:
        """Exact RPC parameters the launch submits."""
        ...

    @property
    def dataset_tag(self) -> Optional[str]:
        """Dataset version tag the session trains on; ``None`` is the
        dataset's current state."""
        ...

    @property
    def warnings(self) -> List[str]:
        """Problems that do not prevent the launch."""
        ...

class SchemaField:
    """A single field descriptor from a trainer or validator schema.

    Describes one hyperparameter: its name, type, default and
    constraints. Nested parameter groups are exposed via ``children``.
    Use the descriptors to build the ``params`` dict for
    :py:meth:`Client.start_training_session`.
    """

    @property
    def name(self) -> Optional[str]:
        """Parameter name — the key to use in the launch params dict."""
        ...

    @property
    def label(self) -> Optional[str]:
        """Human-readable label."""
        ...

    @property
    def description(self) -> Optional[str]:
        """Longer description of the parameter."""
        ...

    @property
    def required(self) -> bool:
        """Whether a value is required to launch."""
        ...

    @property
    def default(self) -> Optional[Parameter]:
        """Default value applied when the parameter is omitted."""
        ...

    @property
    def field_type(self) -> Optional[str]:
        """Field type as a lowercase string (``"int"``, ``"group"``,
        ``"select"``, ...); ``"unknown"`` for types this client version
        does not recognize, ``None`` when the server omits the type."""
        ...

    @property
    def min(self) -> Optional[float]:
        """Minimum value (numeric fields)."""
        ...

    @property
    def max(self) -> Optional[float]:
        """Maximum value (numeric fields)."""
        ...

    @property
    def step(self) -> Optional[float]:
        """Step size (numeric fields)."""
        ...

    @property
    def options(self) -> List[SchemaOption]:
        """Selectable options (``select`` fields)."""
        ...

    @property
    def children(self) -> List[SchemaField]:
        """Nested fields (``group`` fields, or ``bool`` fields that
        reveal sub-parameters when enabled)."""
        ...

    @property
    def is_dropdown(self) -> bool:
        """Render the select as a dropdown."""
        ...

    @property
    def multi_select(self) -> bool:
        """Allow selecting multiple options."""
        ...

    @property
    def is_multi_line(self) -> bool:
        """Render the text input as multi-line."""
        ...

    @property
    def hidden(self) -> bool:
        """Mask the text input (passwords)."""
        ...

    @property
    def numeric_only(self) -> bool:
        """Restrict text input to numeric characters."""
        ...

    @property
    def enable_tags_selection(self) -> bool:
        """Dataset fields: enable dataset tag selection."""
        ...

    @property
    def enable_annotation_set_selection(self) -> bool:
        """Dataset fields: enable annotation set selection."""
        ...

    @property
    def values(self) -> Optional[List[Parameter]]:
        """Slider fields: number of slider handles (1 = value,
        2 = range)."""
        ...

    def __repr__(self) -> str: ...

class ValidatorSchema:
    """A validator parameter schema, as returned by
    :py:meth:`Client.validator_schemas`."""

    @property
    def schema_type(self) -> str:
        """Schema type identifier (matched against a model's trainer
        type)."""
        ...

    @property
    def name(self) -> str:
        """Internal validator name."""
        ...

    @property
    def schema(self) -> List[SchemaField]:
        """The parameter field descriptors."""
        ...

    def __repr__(self) -> str: ...

class ValidationSession:
    """
    This class represents a validation session for a given model and dataset.
    """

    @property
    def id(self) -> ValidationSessionID:
        """
        Returns the unique identifier of the validation session.

        Returns:
            ValidationSessionID: The validation session ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        Returns the unique string identifier of the validation session.

        .. deprecated::
            Use ``str(ValidationSession.id)`` instead. This property will
            be removed in a future version.

        Returns:
            str: The validation session UID.
        """
        ...

    @property
    def name(self) -> str:
        """
        Returns the name of the validation session.

        Returns:
            str: The validation session name.
        """
        ...

    @property
    def description(self) -> str:
        """
        Returns the description of the validation session, if any.

        Returns:
            str: The validation session description or an empty string.
        """
        ...

    @property
    def dataset_id(self) -> DatasetID:
        """
        Returns the ID of the dataset associated with this validation session.

        Returns:
            DatasetID: The dataset ID.
        """
        ...

    @property
    def experiment_id(self) -> ExperimentID:
        """
        Returns the ID of the experiment associated with this validation
        session.

        Returns:
            ExperimentID: The experiment ID.
        """
        ...

    @property
    def training_session_id(self) -> TrainingSessionID:
        """
        Returns the ID of the training session associated with this validation
        session.

        Returns:
            TrainingSessionID: The training session ID.
        """
        ...

    @property
    def annotation_set_id(self) -> AnnotationSetID:
        """
        Returns the ID of the annotation set associated with this validation
        session.

        Returns:
            AnnotationSetID: The annotation set ID.
        """
        ...

    @property
    def params(self) -> Dict[str, Parameter]:
        """
        Returns the parameters associated with this validation session.

        Returns:
            Dict[str, Parameter]: The validation session parameters.
        """
        ...

    @property
    def task(self) -> Task:
        """
        Returns the Docker task associated with the validation session.

        Returns:
            Task: The Docker task object.
        """
        ...

    def metrics(self, client: Optional[Client] = None) -> Dict[str, Parameter]:
        """
        Returns the metrics associated with the validation session.

        New API (v2.6.0+): Uses embedded client reference.
        Deprecated API: Pass client explicitly.

        Args:
            client (Optional[Client]): The EdgeFirst client. Deprecated - omit
                                       to use the embedded client reference.

        Returns:
            Dict[str, Parameter]: The validation session metrics.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.metrics()`` instead.
        """
        ...

    def set_metrics(
        self,
        metrics_or_client: Union[Dict[str, Parameter], Client],
        metrics: Optional[Dict[str, Parameter]] = None,
    ) -> None:
        """
        Sets the metrics for the validation session.

        New API (v2.6.0+): ``session.set_metrics(metrics)``
        Deprecated API: ``session.set_metrics(client, metrics)``

        Args:
            metrics_or_client: Either a metrics dict (new API) or Client
                (deprecated).
            metrics: The metrics dict when using deprecated API.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.set_metrics(metrics)`` instead.
        """
        ...

    def set_platform(self, platform: Union[Dict[str, Any], str]) -> None:
        """
        Records the platform this validation ran on.

        Args:
            platform: The EdgeFirst Profiler ``platform.yaml`` document,
                either as a dict or as JSON or YAML text.

        Raises:
            TypeError: If ``platform`` is neither a dict nor a str, or the
                dict holds a value JSON cannot represent.
            ValueError: If the dict holds NaN or infinity.
            RuntimeError: If Studio rejects the platform, for example an
                unsupported ``schema_version``, or the session has no
                linked task.
        """
        ...

    def artifacts(self, client: Optional[Client] = None) -> List[Artifact]:
        """
        Returns a list of artifacts produced by the validation session.

        New API (v2.6.0+): Uses embedded client reference.
        Deprecated API: Pass client explicitly.

        Note: Returns artifacts from the associated training session.

        Args:
            client (Optional[Client]): The EdgeFirst client. Deprecated - omit
                                       to use the embedded client reference.

        Returns:
            List[Artifact]: A list of artifacts.

        .. deprecated::
            Passing ``client`` is deprecated and will be removed in v3.0.0.
            Use ``session.artifacts()`` instead.
        """
        ...

    def upload_data(
        self,
        client: Client,
        files: List[Tuple[str, Union[str, Path]]],
        folder: Optional[str] = None,
        progress: Optional[Callable[..., None]] = None,
    ) -> None:
        """
        Upload files to this validation session's data folder.

        Args:
            client (Client): The authenticated EdgeFirst client.
            files (List[Tuple[str, Union[str, Path]]]): List of ``(filename,
                path)`` tuples to upload. The path may be either a ``str``
                or a ``pathlib.Path``; PyO3 accepts any ``os.PathLike``.
            folder (Optional[str]): Optional logical subdirectory under the
                session data root.
            progress (Optional[Callable]): Optional progress callback. Supports
                two signatures:

                - ``callback(current, total)`` — basic progress
                - ``callback(current, total, status)`` — with status message

                ``total`` equals the sum of all file sizes in bytes;
                ``current`` tracks aggregate bytes sent across all files
                using a shared atomic counter. ``status`` is always
                ``None`` for uploads.

        Raises:
            RuntimeError: If the upload fails.
        """
        ...

    def download_data(
        self,
        client: Client,
        filename: str,
        output_path: Union[str, Path],
        progress: Optional[Callable[..., None]] = None,
    ) -> None:
        """
        Download a file from this validation session's data folder.

        Args:
            client (Client): The authenticated EdgeFirst client.
            filename (str): Name of the file to download.
            output_path (Union[str, Path]): Local path to write the
                downloaded file.
            progress (Optional[Callable]): Optional progress callback. Supports
                two signatures:

                - ``callback(current, total)`` — basic progress
                - ``callback(current, total, status)`` — with status message

        Raises:
            RuntimeError: If the download fails.
        """
        ...

    def data_list(self, client: Client) -> List[str]:
        """
        List files attached to this validation session's data folder.

        Args:
            client (Client): The authenticated EdgeFirst client.

        Returns:
            List[str]: Flat list of relative file paths
            (e.g. ``"folder/file.txt"``), sorted lexicographically.

        Raises:
            RuntimeError: If the request fails.
        """
        ...

    def download_artifact(self, filename: str) -> bytes:
        """
        Download an artifact file from the associated training session.

        Args:
            filename: Name of the artifact file to download
                (e.g., ``"labels.txt"``).

        Returns:
            bytes: The downloaded file content.

        Raises:
            TypeError: If validation session has no client reference.
                Use ``client.download_artifact(
                validation_session.training_session_id, modelname)``
                to download to disk (note: that variant writes to a
                file rather than returning bytes).

        Example:
            >>> data = validation_session.download_artifact("labels.txt")
        """
        ...

    def download_checkpoint(self, filename: str) -> bytes:
        """
        Download a checkpoint file from the associated training session.

        Args:
            filename: Name of the checkpoint file to download
                (e.g., ``"best.pt"``).

        Returns:
            bytes: The downloaded file content.

        Raises:
            TypeError: If validation session has no client reference.
                Use ``client.download_checkpoint(
                validation_session.training_session_id, checkpoint)``
                to download to disk (note: that variant writes to a
                file rather than returning bytes).

        Example:
            >>> data = validation_session.download_checkpoint("best.pt")
        """
        ...

class Snapshot:
    """
    This class represents a snapshot in EdgeFirst Studio.

    Snapshots are frozen datasets in EdgeFirst Dataset Format (Zip/Arrow pairs)
    used for MCAP uploads with AGTG or dataset backup/migration.
    """

    @property
    def id(self) -> SnapshotID:
        """
        Returns the unique identifier of the snapshot.

        Returns:
            SnapshotID: The snapshot ID.
        """
        ...

    @property
    def uid(self) -> str:
        """
        Returns the unique string identifier of the snapshot.

        .. deprecated::
            Use ``str(Snapshot.id)`` instead. This property will be removed
            in a future version.

        Returns:
            str: The snapshot UID.
        """
        ...

    @property
    def description(self) -> str:
        """
        Returns the description of the snapshot.

        Returns:
            str: The snapshot description.
        """
        ...

    @property
    def status(self) -> str:
        """
        Returns the status of the snapshot (e.g., 'available', 'processing').

        Returns:
            str: The snapshot status.
        """
        ...

    @property
    def path(self) -> str:
        """
        Returns the storage path of the snapshot.

        Returns:
            str: The snapshot path.
        """
        ...

    @property
    def created(self) -> str:
        """
        Returns the creation timestamp of the snapshot.

        Returns:
            str: The snapshot creation timestamp.
        """
        ...

    @overload
    def download(
        self,
        output: str,
        progress: Optional[Progress] = None,
    ) -> None:
        """
        Download this snapshot to a local directory (new API).

        Args:
            output: Output directory path.
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Units are bytes. ``status`` is always ``None`` for this
                operation (single-phase byte-level progress).

                **Timeout note:** Snapshot downloads use the bulk HTTP client
                with an idle per-chunk ``EDGEFIRST_READ_TIMEOUT`` (default 120
                seconds). Bytes arriving reset the timer, so healthy large
                downloads are not interrupted. Raise ``EDGEFIRST_READ_TIMEOUT``
                before creating the client if the link can stall longer than
                that, e.g. ``EDGEFIRST_READ_TIMEOUT=600``. The progress
                callback does not affect timeout configuration.

        Raises:
            TypeError: If snapshot has no client reference.
            Error: If the download fails or times out.

        Example:
            >>> snapshot.download(
            ...     "./output",
            ...     lambda cur, tot, s: print(f"{cur}/{tot} bytes"),
            ... )
        """
        ...

    @overload
    def download(self, client: Client, output: str) -> None:
        """
        Download this snapshot to a local directory (deprecated API).

        .. deprecated::
            Use ``snapshot.download(output)`` without the client parameter.
            This signature will be removed in v3.0.0.
        """
        ...

    def download(
        self,
        output_or_client: Union[str, Client],
        output: Optional[str] = None,
        progress: Optional[Progress] = None,
    ) -> None:
        """Download this snapshot to a local directory."""
        ...

    def delete(self) -> None:
        """
        Delete this snapshot.

        Requires an embedded client reference (snapshots returned by the
        client methods automatically have one).

        Raises:
            TypeError: If snapshot has no client reference.
                Use ``client.delete_snapshot(snapshot.id)`` instead.

        Example:
            >>> snapshot.delete()
        """
        ...

    def restore(
        self,
        project_id: Union[ProjectID, str],
        topics: Optional[List[str]] = None,
        autolabel: Optional[List[str]] = None,
        autodepth: bool = False,
        dataset_name: Optional[str] = None,
        dataset_description: Optional[str] = None,
        *,
        dataset_id: Optional[DatasetUID] = None,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        preferred_topic: Optional[str] = None,
        fps: Optional[int] = None,
        model_session: Optional[TrainingSessionUID] = None,
        model_artifact: Optional[str] = None,
    ) -> SnapshotRestoreResult:
        """
        Restore this snapshot into a dataset of the project.

        Requires an embedded client reference (snapshots returned by the
        client methods automatically have one). Takes the same arguments as
        :meth:`Client.restore_snapshot` without ``snapshot_id``. Studio
        servers before 4.7.2 ignore ``topics``, ``preferred_topic``,
        ``model_session`` and ``model_artifact``.

        Args:
            project_id: The project to restore into (ProjectID or string like
                ``"p-xxx"``).
            topics: Topic kinds to import: ``camera_jpeg``, ``camera_h264``,
                ``radar_pcd``, ``radar_cube``, ``lidar_pcd``,
                ``lidar_depth_map``, ``lidar_reflect_map``, ``pose``,
                ``location``. None or empty imports every kind. A kind is not
                an MCAP topic path.
            autolabel: COCO class labels to auto-annotate. None or empty
                imports the annotations stored in the snapshot.
            autodepth: Whether to generate depth maps (Maivin/Raivin cameras
                only).
            dataset_name: Name for a new dataset. None or empty names it
                after the snapshot file. A non-empty name cannot be combined
                with ``dataset_id``.
            dataset_description: Description for a new dataset. None or empty
                uses the server's default. A non-empty description cannot be
                combined with ``dataset_id``.
            dataset_id: Existing dataset to import into (default: a new
                dataset).
            annotation_set_id: Annotation set of ``dataset_id`` to import into
                (default: a new annotation set named "annotations"). Requires
                ``dataset_id``.
            preferred_topic: MCAP topic path that drives the output, one sample
                per kept message, for example ``"/camera/h264"``. None or empty
                picks the H.264 topic, then the JPEG topic, then the topic with
                the most messages. The restore task fails with
                ``PreferredTopicNotFound`` if the topic is not in the MCAP.
            fps: Frames per second to import. None or 0 imports at the FPS
                recorded in the MCAP; Studio servers before 4.7.2 import at 1
                FPS unless an FPS above 0 is given.
            model_session: Training session whose ONNX model auto-annotates
                the import. Requires ``model_artifact``; cannot be combined
                with ``autolabel``.
            model_artifact: ONNX artifact of ``model_session``, for example
                ``"model.fp32.onnx"``. Requires ``model_session``.

        Returns:
            :class:`SnapshotRestoreResult` with the destination dataset,
            annotation set and restore task.

        Raises:
            ValueError: For a malformed ID, an empty COCO label or model
                artifact, an empty entry or a topic path in ``topics``, a
                negative ``fps``, an annotation set that is not in
                ``dataset_id``, or a combination of options described above
                as not allowed. No restore is requested.
            TypeError: For an ID that is not a str, an int or an ID object.
            TypeError: If the snapshot has no client reference. Use
                ``client.restore_snapshot(project_id, snapshot.id, ...)``
                instead.
            RuntimeError: If the server rejects the restore, for example when
                the snapshot does not exist.

        Example:
            >>> result = snapshot.restore(
            ...     "p-abc123",
            ...     autolabel=["person", "car"],
            ...     dataset_name="Restored Dataset",
            ... )
            >>> result = snapshot.restore(
            ...     "p-abc123",
            ...     dataset_id="ds-12",
            ...     annotation_set_id="as-34",
            ...     fps=2,
            ... )
        """
        ...

class SnapshotRestoreResult:
    """
    Result of a snapshot restore operation.

    Contains information about the dataset created from restoring a snapshot,
    including the dataset ID, annotation set ID, and associated task ID for
    tracking the restore process.
    """

    @property
    def id(self) -> SnapshotID:
        """
        Returns the unique identifier of the snapshot that was restored.

        Returns:
            SnapshotID: The snapshot ID.
        """
        ...

    @property
    def description(self) -> str:
        """
        Returns the description of the restore operation.

        Returns:
            str: The restore description.
        """
        ...

    @property
    def dataset_name(self) -> str:
        """
        Returns the name of the created dataset.

        Returns:
            str: The dataset name.
        """
        ...

    @property
    def dataset_id(self) -> DatasetID:
        """
        Returns the ID of the dataset created from the restore.

        Returns:
            DatasetID: The dataset ID.
        """
        ...

    @property
    def annotation_set_id(self) -> AnnotationSetID:
        """
        Returns the ID of the annotation set in the restored dataset.

        Returns:
            AnnotationSetID: The annotation set ID.
        """
        ...

    @property
    def task_id(self) -> TaskID | None:
        """
        Returns the ID of the task processing the restore operation.

        Returns:
            TaskID | None: The task ID for tracking progress, or None.
        """
        ...

    @property
    def date(self) -> str | None:
        """
        Returns the timestamp when the restore was initiated.

        The ``snapshots.restore`` response does not always include a date, so
        this may be None.

        Returns:
            str | None: The restore timestamp, or None if not provided.
        """
        ...

class SnapshotFromDatasetResult:
    """
    Result of creating a snapshot from a dataset.

    Contains the snapshot ID and task ID for monitoring the creation progress.
    """

    @property
    def id(self) -> SnapshotID:
        """
        Returns the unique identifier of the created snapshot.

        Returns:
            SnapshotID: The snapshot ID.
        """
        ...

    @property
    def task_id(self) -> TaskID | None:
        """
        Returns the ID of the task processing the snapshot creation.

        Returns:
            TaskID | None: The task ID for tracking progress, or None if
                the operation completed synchronously.
        """
        ...

class FileTokenStorage:
    """
    File-based token storage for desktop platforms.

    Stores the authentication token in a file on the local filesystem. By
    default, uses the platform-specific config directory:

    - Linux: ``~/.config/EdgeFirst Studio/token``
    - macOS: ``~/Library/Application Support/ai.EdgeFirst.EdgeFirst-Studio/
      token``
    - Windows: ``C:\\Users\\<User>\\AppData\\Roaming\\EdgeFirst\\
      EdgeFirst Studio\\token``

    Examples:
        Using default path:

        >>> storage = FileTokenStorage()
        >>> print(storage.path)  # Platform-specific default path

        Using custom path:

        >>> storage = FileTokenStorage.with_path("/custom/path/token")
        >>> storage.store("my-token")
        >>> token = storage.load()  # Returns "my-token"
        >>> storage.clear()  # Removes the token file
    """

    def __init__(self) -> None:
        """
        Create a new FileTokenStorage using the default platform
        config directory.

        Raises:
            RuntimeError: If the config directory cannot be determined.
        """
        ...

    @staticmethod
    def with_path(path: str) -> "FileTokenStorage":
        """
        Create a new FileTokenStorage with a custom file path.

        Args:
            path: The file path where the token will be stored.

        Returns:
            A new FileTokenStorage instance using the specified path.

        Examples:
            >>> storage = FileTokenStorage.with_path("/tmp/my_token")
            >>> storage.store("test-token")
        """
        ...

    @property
    def path(self) -> Path:
        """
        Returns the path where the token is stored.

        Returns:
            The file path used for token storage.
        """
        ...

    def store(self, token: str) -> None:
        """
        Store the authentication token to the file.

        Creates parent directories if they don't exist.

        Args:
            token: The token string to store.

        Raises:
            RuntimeError: If the token cannot be written.
        """
        ...

    def load(self) -> Optional[str]:
        """
        Load the stored authentication token from the file.

        Returns:
            The stored token string, or None if no token is stored.

        Raises:
            RuntimeError: If the token file exists but cannot be read.
        """
        ...

    def clear(self) -> None:
        """
        Clear the stored authentication token by removing the file.

        Does not raise an error if the file doesn't exist.

        Raises:
            RuntimeError: If the file exists but cannot be removed.
        """
        ...

    def __repr__(self) -> str:
        """Return a string representation of the storage."""
        ...

class MemoryTokenStorage:
    """
    In-memory token storage (no persistence).

    Stores the authentication token in memory only. The token is lost when
    the application exits. This is useful for:

    - Testing
    - Mobile platforms that use custom secure storage
    - Applications that don't need token persistence

    Examples:
        >>> storage = MemoryTokenStorage()
        >>> storage.store("my-token")
        >>> token = storage.load()  # Returns "my-token"
        >>> storage.clear()
        >>> token = storage.load()  # Returns None
    """

    def __init__(self) -> None:
        """Create a new MemoryTokenStorage."""
        ...

    def store(self, token: str) -> None:
        """
        Store the authentication token in memory.

        Args:
            token: The token string to store.
        """
        ...

    def load(self) -> Optional[str]:
        """
        Load the stored authentication token from memory.

        Returns:
            The stored token string, or None if no token is stored.
        """
        ...

    def clear(self) -> None:
        """
        Clear the stored authentication token from memory.
        """
        ...

    def __repr__(self) -> str:
        """Return a string representation of the storage."""
        ...

class VersionTag:
    """
    A version tag marking a specific point in a dataset's changelog history.

    Version tags are immutable snapshots that record the dataset's state
    (image count, annotation counts, label count, etc.) at the time of
    creation. They can be used to query historical data or restore the
    dataset to a previous state.
    """

    @property
    def id(self) -> int:
        """The unique identifier for this version tag."""
        ...

    @property
    def dataset_id(self) -> DatasetID:
        """The dataset this tag belongs to."""
        ...

    @property
    def name(self) -> str:
        """The name of the version tag (e.g., ``"v1.0"``)."""
        ...

    @property
    def serial(self) -> int:
        """The changelog serial number this tag references."""
        ...

    @property
    def description(self) -> str:
        """The description of the version tag."""
        ...

    @property
    def created_by(self) -> str:
        """The username that created this tag."""
        ...

    @property
    def created_at(self) -> str:
        """ISO 8601 timestamp of when this tag was created."""
        ...

    @property
    def image_count(self) -> int:
        """Number of images at tag time."""
        ...

    @property
    def annotation_counts(self) -> Dict[str, int]:
        """Annotation counts by type (e.g., ``{"box": 150000}``)."""
        ...

    @property
    def sensor_counts(self) -> Dict[str, int]:
        """Sensor data counts by type (e.g., ``{"lidar": 25000}``)."""
        ...

    @property
    def label_count(self) -> int:
        """Number of labels at tag time."""
        ...

    @property
    def annotation_set_count(self) -> int:
        """Number of annotation sets at tag time."""
        ...

    @property
    def snapshot_id(self) -> Optional[int]:
        """Optional snapshot export ID."""
        ...

    @property
    def is_current(self) -> bool:
        """
        Whether this tag is the dataset's current tag (i.e. matches
        ``Dataset.tag_id``).
        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...

class ChangelogEntry:
    """
    A single entry in the dataset changelog, recording one modification.
    """

    @property
    def id(self) -> int:
        """The unique identifier for this changelog entry."""
        ...

    @property
    def dataset_id(self) -> DatasetID:
        """The dataset this entry belongs to."""
        ...

    @property
    def serial(self) -> int:
        """The monotonic serial number for this change."""
        ...

    @property
    def entity_type(self) -> str:
        """The entity type (image, annotation, label, etc.)."""
        ...

    @property
    def operation(self) -> str:
        """The operation (create, update, delete, etc.)."""
        ...

    @property
    def entity_id(self) -> Optional[int]:
        """The optional entity ID affected by this change."""
        ...

    @property
    def change_data(self) -> Any:
        """The change details as a Python object (dict, list, or primitive)."""
        ...

    @property
    def username(self) -> str:
        """The username that made this change."""
        ...

    @property
    def organization_id(self) -> int:
        """The organization ID."""
        ...

    @property
    def created_at(self) -> str:
        """ISO 8601 timestamp of when this change was recorded."""
        ...

    @property
    def message(self) -> str:
        """Optional message associated with this change."""
        ...

    @property
    def s3_version_ids(self) -> List[Any]:
        """S3 version IDs associated with this change."""
        ...

    def __repr__(self) -> str: ...

class ChangelogResponse:
    """
    Paginated response from the version changelog endpoint.
    """

    @property
    def entries(self) -> List[ChangelogEntry]:
        """The changelog entries in this page."""
        ...

    @property
    def count(self) -> int:
        """Total number of entries matching the query."""
        ...

    @property
    def continue_token(self) -> str:
        """Token to pass for the next page of results."""
        ...

    @property
    def from_serial(self) -> Optional[int]:
        """The starting serial number of the query range."""
        ...

    @property
    def to_serial(self) -> Optional[int]:
        """The ending serial number of the query range."""
        ...

    def __repr__(self) -> str: ...

class DatasetSummary:
    """
    Cached metrics summary for a dataset's current state.
    """

    @property
    def dataset_id(self) -> DatasetID:
        """The dataset ID."""
        ...

    @property
    def current_serial(self) -> int:
        """The current changelog serial number."""
        ...

    @property
    def image_count(self) -> int:
        """Total number of images."""
        ...

    @property
    def annotation_counts(self) -> Dict[str, int]:
        """Annotation counts by type."""
        ...

    @property
    def sensor_counts(self) -> Dict[str, int]:
        """Sensor data counts by type."""
        ...

    @property
    def label_count(self) -> int:
        """Total number of labels."""
        ...

    @property
    def annotation_set_count(self) -> int:
        """Total number of annotation sets."""
        ...

    @property
    def last_updated(self) -> str:
        """ISO 8601 timestamp of the last summary update."""
        ...

    def __repr__(self) -> str: ...

class VersionCurrentResponse:
    """
    Response from the version current endpoint with serial, tags, and summary.
    """

    @property
    def dataset_id(self) -> DatasetID:
        """The dataset ID."""
        ...

    @property
    def current_serial(self) -> int:
        """The current changelog serial number."""
        ...

    @property
    def latest_tag(self) -> Optional[VersionTag]:
        """The most recent version tag, if any."""
        ...

    @property
    def tags(self) -> List[VersionTag]:
        """All version tags for the dataset."""
        ...

    @property
    def summary(self) -> Optional[DatasetSummary]:
        """The dataset summary, if available."""
        ...

    def __repr__(self) -> str: ...

class RestoreResult:
    """
    Result from restoring a dataset to a specific version tag.
    """

    @property
    def success(self) -> bool:
        """Whether the restore was successful."""
        ...

    @property
    def new_serial(self) -> int:
        """The new changelog serial number after restore."""
        ...

    @property
    def restored_from_tag(self) -> str:
        """The name of the tag that was restored from."""
        ...

    @property
    def restored_from_serial(self) -> int:
        """The serial number of the tag that was restored from."""
        ...

    @property
    def restored_counts_images(self) -> int:
        """Number of images restored."""
        ...

    @property
    def restored_counts_labels(self) -> int:
        """Number of labels restored."""
        ...

    @property
    def restored_counts_annotation_sets(self) -> int:
        """Number of annotation sets restored."""
        ...

    @property
    def message(self) -> str:
        """A human-readable message about the restore operation."""
        ...

    def __repr__(self) -> str: ...

class Client:
    """
    Main client for interacting with EdgeFirst Studio Server.

    The EdgeFirst Client handles the connection to the EdgeFirst Studio Server
    and manages authentication, RPC calls, and data operations. It provides
    methods for managing projects, datasets, experiments, training sessions,
    and various utility functions for data processing.

    The client supports multiple authentication methods and can work with both
    SaaS and self-hosted EdgeFirst Studio instances.

    Features:
        - **Authentication**: Token-based authentication with automatic
          persistence
        - **Dataset Management**: Upload, download, and manipulate datasets
        - **Project Operations**: Create and manage projects and experiments
        - **Training & Validation**: Submit and monitor ML training jobs
        - **Data Integration**: Convert between EdgeFirst datasets and popular
          formats
        - **Progress Tracking**: Real-time progress updates for long-running
          operations

    Examples:
        Basic client setup and authentication:

        >>> # Create a new client and authenticate (builder pattern)
        >>> client = Client().with_login("your-email@example.com", "password")

        >>> # Or use an existing token
        >>> client = Client().with_token("your-token-here")

        >>> # Get organization and list projects
        >>> org = client.organization()
        >>> projects = client.projects()  # Returns all projects
        >>> filtered = client.projects("project-name")  # Filter by name

        >>> # Work with datasets
        >>> dataset = client.dataset("ds-abc123")
        >>> datasets = client.datasets()  # List all datasets

    See also:
        Repository examples: ``examples/01_authentication.py`` (auth),
        ``examples/04_polars_dataframe.py`` (DataFrames),
        ``examples/06_create_annotations.py`` (populate_samples).

    Note:
        The client also provides various utility methods for interacting with
        datasets and converting them to and from Polars DataFrames.
    """

    def __init__(
        self,
        token: Optional[str] = None,
        username: Optional[str] = None,
        password: Optional[str] = None,
        server: Optional[str] = None,
        use_token_file: bool = True,
    ) -> None:
        """
        Create a new EdgeFirst client instance.  The client has a few options
        for authentication.  A token can be provided directly to the client
        which is used to authenticate the client with the server and includes
        the server instance information.  Alternatively, a username and
        password can be provided to the client along with an optional server
        otherwise the default of "saas" is used.  If none of these options are
        provided the client will use the local user's configuration file to
        read the last saved token unless the `use_token_file` parameter is set
        to false.

        Args:
            token (Optional[str]): The authentication token for the client.
                                   If provided, this is used to authenticate
                                   the client with the server.
            username (Optional[str]): The username to log in to Studio.
            password (Optional[str]): The password to log in to Studio.
            server (Optional[str]): The server to connect to.  If not provided,
                                    the default server "saas" is used.
            use_token_file (bool): Whether to use the local token file for
                                   authentication if no token, username, or
                                   password is provided.  Defaults to true.

        See also:
            After ``edgefirst-client login``, ``Client()`` loads the cached
            token automatically. See ``examples/01_authentication.py``.
        """
        ...

    def version(self) -> str:
        """
        Return the version of the EdgeFirst Studio server for the current
        client connection.

        Returns:
            str: The version of the server.
        """
        ...

    def token(self) -> str:
        """
        Return the token used to authenticate the client with the server.  When
        logging into the server using a username and password, the token is
        returned by the server and stored in the client for future
        interactions.

        Returns:
            str: The token used to authenticate the client with the server.
        """
        ...

    def verify_token(self):
        """
        Verify the token used to authenticate the client with the server.  This
        method is used to ensure that the token is still valid and has not
        expired.  If the token is invalid, the server will return an error and
        the client will need to login again.

        Raises:
            Error: If the token is invalid or expired.
        """
        ...

    def renew_token(self):
        """
        Renew the token used to authenticate the client with the server.  This
        method is used to extend the expiration time of the token.  If the
        token is invalid or expired, the server will return an error and the
        client will need to login again.

        Raises:
            Error: If the token is invalid or expired.
        """
        ...

    def save_token(self) -> None:
        """
        Persist the current authentication token to the configured storage.

        The token is written using the client's configured storage backend.
        When no custom storage has been configured, the token is saved to an
        OS-appropriate default location determined at runtime. Use
        :class:`FileTokenStorage` to discover the default path for the
        current platform rather than hard-coding it.

        Raises:
            Error: If the token cannot be written to storage.

        Example:
            >>> client = Client().with_login("user@example.com", "password")
            >>> client.save_token()
        """
        ...

    @property
    def token_expiration(self) -> datetime:
        """
        Return the expiration date of the token used to authenticate the
        client with the server.

        Returns:
            datetime: The expiration date of the token.
        """
        ...

    def logout(self) -> None:
        """
        Logout from the server and clear the stored token.

        Clears both the in-memory token and any persisted token in storage.
        After calling this method, the client will need to authenticate again
        before making API calls that require authentication.

        Examples:
            >>> client = Client().with_login("user@example.com", "password")
            >>> client.logout()  # Token is cleared from memory and storage
        """
        ...

    def with_server(self, server: str) -> "Client":
        """
        Returns a new client connected to the specified server instance.

        The server parameter is an instance name that maps to a URL:

        - ``""`` or ``"saas"`` → ``https://edgefirst.studio`` (default)
        - ``"test"`` → ``https://test.edgefirst.studio``
        - ``"stage"`` → ``https://stage.edgefirst.studio``
        - ``"dev"`` → ``https://dev.edgefirst.studio``
        - ``"{name}"`` → ``https://{name}.edgefirst.studio``

        Server Selection Priority:
            1. **Token's server** (highest) - JWT tokens encode their server.
            2. **with_server()** - Used when logging in or no token exists.
            3. **Default "saas"** - If no token and no server specified.

        Token handling:
            If the client already points at this server, it keeps its token.
            If the server differs, the returned client has no token; a token
            held in token storage stays there until the next login,
            ``with_token()`` or ``logout()``. Use ``parse_token_server()`` to
            check a token's server before calling this method.

        Args:
            server: The server instance name.

        Returns:
            A new Client configured for the specified server.

        Examples:
            >>> client = Client().with_server("test")
            >>> print(client.url)  # https://test.edgefirst.studio
        """
        ...

    def with_url(self, url: str) -> "Client":
        """
        Returns a new client pointed at an explicit URL.

        Args:
            url: Full base URL (e.g. "https://studio.example.com").

        Returns:
            Client: A new client connected to the specified URL.

        Raises:
            Error: If the URL is malformed or insecure (plain http:// to a
                non-loopback host).

        Example:
            >>> client = Client().with_url("https://studio.example.com")
        """
        ...

    def with_storage(
        self, storage: Union[FileTokenStorage, MemoryTokenStorage, Any]
    ) -> "Client":
        """
        Returns a new client with the specified token storage backend.

        Use this to configure custom token storage, such as platform-specific
        secure storage (iOS Keychain, Android EncryptedSharedPreferences).
        A token held in the storage is loaded, and the client points at the
        server that token was issued for.

        The storage can be a built-in storage class (FileTokenStorage,
        MemoryTokenStorage) or any Python object that implements the storage
        protocol with ``store(token: str)``, ``load() -> Optional[str]``, and
        ``clear()`` methods.

        Args:
            storage: The token storage backend to use.

        Returns:
            A new Client configured with the specified storage.

        Examples:
            Using built-in storage:

            >>> storage = FileTokenStorage.with_path("/custom/path/token")
            >>> client = Client().with_storage(storage)

            Using custom Python storage:

            >>> class MyStorage:
            ...     def __init__(self):
            ...         self._token = None
            ...     def store(self, token):
            ...         self._token = token
            ...     def load(self):
            ...         return self._token
            ...     def clear(self):
            ...         self._token = None
            >>> client = Client().with_storage(MyStorage())
        """
        ...

    def with_memory_storage(self) -> "Client":
        """
        Returns a new client with in-memory token storage (no persistence).

        Tokens stored in memory are lost when the application exits. This is
        useful for testing or when persistence is handled externally.

        Returns:
            A new Client with memory-only token storage.

        Examples:
            >>> client = (
            ...     Client()
            ...     .with_memory_storage()
            ...     .with_login("user@example.com", "password")
            ... )
            >>> # Token is stored in memory only, not persisted to disk
        """
        ...

    def with_no_storage(self) -> "Client":
        """
        Returns a new client with no token storage.

        Tokens are not persisted and the client starts without any
        stored token. Use this when you want full control over token
        management.

        Returns:
            A new Client with no token storage.

        Examples:
            >>> client = Client().with_no_storage()
        """
        ...

    def with_login(self, username: str, password: str) -> "Client":
        """
        Returns a new client authenticated with the specified credentials.

        This is a builder-style alternative to calling ``login()`` after
        creating the client. The token is stored in the configured storage.

        Args:
            username: The username to log in to EdgeFirst Studio.
            password: The password to log in to EdgeFirst Studio.

        Returns:
            A new Client authenticated with the specified credentials.

        Raises:
            RuntimeError: If authentication fails.

        Examples:
            >>> client = (Client()
            ...     .with_server("test")
            ...     .with_login("user@example.com", "password"))
        """
        ...

    def with_token(self, token: str) -> "Client":
        """
        Returns a new client authenticated with the specified token.

        This is a builder-style way to provide an existing authentication
        token. The token is stored in the configured storage.

        Args:
            token: The authentication token.

        Returns:
            A new Client authenticated with the specified token.

        Examples:
            >>> client = Client().with_token("eyJ...")
        """
        ...

    @property
    def username(self) -> str:
        """
        Return the username associated with the current client.

        Returns:
            str: The username associated with the current client.

        Raises:
            Error: If the username cannot be accessed.
        """
        ...

    @property
    def url(self) -> str:
        """
        Return the server URL associated with the current client.

        Returns:
            str: The server URL associated with the current client.
        """
        ...

    @property
    def server(self) -> str:
        """
        Return the server name for the current client.

        Extracts the server name from the client's URL:
        - ``https://edgefirst.studio`` → ``"saas"``
        - ``https://test.edgefirst.studio`` → ``"test"``
        - ``https://{name}.edgefirst.studio`` → ``"{name}"``

        Returns:
            str: The server name (e.g., "saas", "test", "stage").
        """
        ...

    def organization(self) -> Organization:
        """
        Return the organization associated with the current user.  The
        organization is the top-level entity in EdgeFirst Studio and contains
        projects, datasets, trainers, and trainer sessions.

        Returns:
            Organization: The organization associated with the current user.

        Raises:
            Error: If the organization cannot be accessed.
        """
        ...

    def usage_summary(self) -> UsageSummary:
        """
        Get the billing usage summary for the authenticated organization.

        Returns:
            UsageSummary: Credits, funds, and total spendable balance.
        """
        ...

    def download(self, url: str) -> bytes:
        """
        Download raw bytes from an absolute URL.

        Args:
            url: Absolute URL (must start with "http://" or "https://").

        Returns:
            bytes: The downloaded content.

        Raises:
            Error: If the URL is not absolute, or the request fails.
        """
        ...

    def projects(self, name: Optional[str] = None) -> List[Project]:
        """
        Returns a list of projects available to the user.  The projects are
        returned as a vector of Project objects.  If the name parameter is
        provided, only projects containing the specified name will be returned.

        Projects are the top-level organizational unit in EdgeFirst Studio.
        Projects contain datasets, trainers, and trainer sessions.  Projects
        are used to group related datasets and trainers together.

        Args:
            name (Optional[str]): The name of the project to filter by.

        Returns:
            List[Project]: A list of accessible projects.
        """
        ...

    def project(self, project_id: ProjectUID) -> Project:
        """
        Return the project with the specified project ID.  If the project does
        not exist, an error is returned.

        Args:
            project_id (ProjectUID): The ID of the project to retrieve.

        Returns:
            Project: The requested project.

        Raises:
            Error: If the project does not exist or cannot be accessed.
        """
        ...

    def datasets(
        self, project_id: ProjectUID, name: Optional[str] = None
    ) -> List[Dataset]:
        """
        Returns a list of datasets available to the user.  The datasets are
        returned as a vector of Dataset objects.  If a name is provided, only
        datasets with that name are returned.

        Args:
            project_id (ProjectUID): The project ID whose datasets to get.
            name (Optional[str]): The name of the dataset to filter by.

        Returns:
            List[Dataset]: A list of datasets.
        """
        ...

    def dataset(self, dataset_id: DatasetUID) -> Dataset:
        """
        Return the dataset with the specified dataset ID.  If the dataset does
        not exist, an error is returned.

        Args:
            dataset_id (DatasetUID): The ID of the dataset.

        Returns:
            Dataset: The requested dataset.

        Raises:
            Error: If the dataset does not exist or cannot be accessed.
        """
        ...

    def labels(
        self, dataset_id: DatasetUID, version: Optional[str] = None
    ) -> List[Label]:
        """
        Get the labels associated with the dataset.

        Args:
            dataset_id: The dataset identifier.
            version: Optional version tag name to query labels at that
                point in time. When omitted, returns labels at HEAD.

        Returns:
            List[Label]: Labels defined for the dataset.
        """
        ...

    def add_label(
        self, dataset_id: DatasetUID, name: str, index: Optional[int] = None
    ) -> None:
        """
        Add a label to the dataset, optionally preserving its source index.

        When ``index`` is ``None``, the server assigns the next available
        ``label_index``. When set, the index is pinned via a two-pass
        ``label.update`` — use this to preserve COCO ``category_id`` or other
        non-contiguous source indices across upload/download round-trips.

        Args:
            dataset_id (DatasetUID): The dataset identifier (string, int, or
                DatasetID object).
            name (str): Label name, must be unique within the dataset.
            index (int, optional): Source-faithful ``label_index`` to assign.
                Defaults to ``None`` (server-assigned).

        Raises:
            Error: If the requested index is already held by a different label.

        Example:
            >>> client.add_label(dataset_id, "person")
            >>> client.add_label(dataset_id, "car", index=3)
        """
        ...

    def add_labels(
        self,
        dataset_id: DatasetUID,
        names: List[str],
        indices: Optional[List[Optional[int]]] = None,
    ) -> None:
        """
        Add multiple labels in one request, optionally assigning
        source-faithful indices.

        When ``indices`` is ``None``, creates all labels with server-assigned
        indices in a single ``label.add2`` request. When provided, each label
        is created then its index pinned via a two-pass ``label.update``.
        Existing labels are skipped without error. The two-pass strategy avoids
        collisions when labels within the same batch would swap positions.

        Args:
            dataset_id (DatasetUID): The dataset identifier (string, int, or
                DatasetID object).
            names (List[str]): Label names to create.
            indices (List[Optional[int]], optional): Parallel list of
                ``label_index`` values. Must have the same length as ``names``
                when provided. Use ``None`` entries to let the server assign
                specific labels. Defaults to ``None`` (all server-assigned).

        Raises:
            Error: If ``indices`` length differs from ``names``, or if any
                requested index conflicts with an existing unrelated label.

        Example:
            >>> client.add_labels(dataset_id, ["person", "car", "truck"])
            >>> client.add_labels(dataset_id, ["person", "car"],
            ...                   indices=[1, 3])
            >>> client.add_labels(dataset_id, ["a", "b"], indices=[None, 5])
        """
        ...

    def remove_label(self, label_id: int) -> None:
        """Remove a label from the dataset."""
        ...

    def update_label(self, label: Label) -> None:
        """
        Update the properties of a label.

        Args:
            label (Label): The label to update with modified properties.

        Raises:
            Error: If the label does not exist or cannot be updated.
        """
        ...

    def group_summary(self, dataset_id: DatasetUID) -> GroupSummary:
        """
        Count the images and sequences in each group of a dataset.

        Args:
            dataset_id (DatasetUID): The dataset identifier.

        Returns:
            GroupSummary: Totals, per-group counts and the number of
                sequences spread over more than one group.

        Examples:
            >>> summary = client.group_summary(dataset_id)
            >>> for g in summary.groups:
            ...     print(g.name, g.images, g.sequences)
        """
        ...

    def create_groups(
        self, dataset_id: DatasetUID, names: List[str]
    ) -> List[Group]:
        """
        Create groups in a dataset. Existing names are returned unchanged.

        Args:
            dataset_id (DatasetUID): The dataset identifier.
            names (List[str]): The group names to create.

        Returns:
            List[Group]: The requested groups.
        """
        ...

    def rename_group(self, group_id: int, name: str) -> Group:
        """
        Rename a group.

        Args:
            group_id (int): The numeric group ID.
            name (str): The new group name.

        Returns:
            Group: The renamed group.
        """
        ...

    def delete_group(self, group_id: int) -> int:
        """
        Delete a group. Its samples become ungrouped.

        Args:
            group_id (int): The numeric group ID.

        Returns:
            int: The number of samples that became ungrouped.
        """
        ...

    def split_groups(
        self,
        dataset_id: DatasetUID,
        targets: Union[Dict[str, float], List[Tuple[str, float]]],
        scope: str = "ungrouped",
        from_groups: Optional[List[str]] = None,
        include_ungrouped: bool = True,
        seed: Optional[str] = None,
        dry_run: bool = False,
    ) -> SplitReport:
        """
        Randomly split a dataset's samples into groups by percentage.

        Random splits keep each sequence in one group by default; individual
        samples can still be moved to any group.

        Args:
            dataset_id (DatasetUID): The dataset identifier.
            targets: Group names and their percentages, as a dict (insertion
                order is kept) or a list of ``(name, percent)`` tuples.
            scope (str): ``"ungrouped"`` (default), ``"groups"`` or
                ``"all"``.
            from_groups (Optional[List[str]]): Groups to redistribute.
                Required when ``scope`` is ``"groups"``; invalid otherwise.
            include_ungrouped (bool): With ``scope="groups"``, also split
                the ungrouped samples. Defaults to True.
            seed (Optional[str]): Seed for a reproducible split. The server
                picks one if omitted.
            dry_run (bool): Report the outcome without changing anything.

        Returns:
            SplitReport: The seed, scope and per-group outcome.

        Raises:
            ValueError: If ``scope`` is unknown, ``from_groups`` does not
                match ``scope``, ``targets`` is empty, or a percent is
                negative or not finite.

        Examples:
            >>> report = client.split_groups(
            ...     dataset_id, {"train": 70, "val": 20, "test": 10}
            ... )
            >>> print(report.seed)
        """
        ...

    def set_samples_group(
        self,
        dataset_id: DatasetUID,
        group: Optional[str],
        sample_ids: Optional[List[Union[str, int, SampleID]]] = None,
        sequence_uuids: Optional[List[str]] = None,
    ) -> int:
        """
        Assign samples, or whole sequences, to a group; None unassigns them.

        Provide exactly one of ``sample_ids`` and ``sequence_uuids``. The
        group is created if it does not exist. Large selections are sent in
        chunks of 100,000 ids.

        Args:
            dataset_id (DatasetUID): The dataset identifier.
            group (Optional[str]): The group name, or None to remove the
                samples from their group.
            sample_ids: Sample identifiers (string, int, or SampleID).
            sequence_uuids (Optional[List[str]]): Sequence UUIDs; every
                sample of each sequence is affected.

        Returns:
            int: The number of samples updated.

        Raises:
            ValueError: If not exactly one selector is given, or a sequence
                UUID is blank or contains a NUL character.
        """
        ...

    def groups(self, dataset_id: DatasetUID) -> List[Group]:
        """
        List all groups for a dataset.

        Groups organize samples into logical subsets such as "train",
        "val", and "test". This method retrieves all groups that have
        been created for the specified dataset.

        Args:
            dataset_id (DatasetUID): The dataset identifier. Can be a
                string ID, integer, or DatasetID object.

        Returns:
            List[Group]: All groups associated with this dataset.
                Returns an empty list if no groups have been created.

        Raises:
            Error: If the dataset does not exist or cannot be accessed.

        Examples:
            List all groups in a dataset:

            >>> groups = client.groups(dataset_id)
            >>> for group in groups:
            ...     print(f"{group.name} (id={group.id})")
            train (id=1)
            val (id=2)
            test (id=3)

            Check if a specific group exists:

            >>> groups = client.groups(dataset_id)
            >>> group_names = [g.name for g in groups]
            >>> if "train" in group_names:
            ...     print("Training group exists")

        See Also:
            get_or_create_group: Create or retrieve a group by name.
            group_summary: Per-group image and sequence counts.
            Group: The group class with id and name properties.
        """
        ...

    def dataset_tags(self, dataset_id: DatasetUID) -> List[Tag]:
        """
        List the legacy free-form tags for a dataset.

        Unrelated to dataset version tags — see `version_tag_list` for the
        dataset-versioning tag feature.

        Args:
            dataset_id: The dataset identifier (string, int, or DatasetID).

        Returns:
            List[Tag]: The dataset's tags, creation-ordered (highest id
            newest).
        """
        ...

    def get_or_create_group(self, dataset_id: DatasetUID, name: str) -> int:
        """
        Get an existing group by name or create a new one.

        This method is idempotent: calling it multiple times with the
        same name returns the same group ID. This makes it safe to use
        in concurrent workflows without coordination between workers.

        Args:
            dataset_id (DatasetUID): The dataset identifier. Can be a
                string ID, integer, or DatasetID object.
            name (str): The group name (e.g., "train", "val", "test").
                Group names are case-sensitive and must be unique
                within the dataset.

        Returns:
            int: The group ID, which can be passed to
                :meth:`set_sample_group_id`.

        Raises:
            Error: If the dataset does not exist or the group cannot
                be created.

        Examples:
            Create groups for a typical train/val/test split:

            >>> train_id = client.get_or_create_group(dataset_id, "train")
            >>> val_id = client.get_or_create_group(dataset_id, "val")
            >>> test_id = client.get_or_create_group(dataset_id, "test")

            Idempotent behavior - safe to call multiple times:

            >>> id1 = client.get_or_create_group(dataset_id, "train")
            >>> id2 = client.get_or_create_group(dataset_id, "train")
            >>> assert id1 == id2  # Same ID returned

            Assign samples after creating groups:

            >>> train_id = client.get_or_create_group(dataset_id, "train")
            >>> for sample in training_samples:
            ...     client.set_sample_group_id(sample.id, train_id)

        See Also:
            groups: List all groups for a dataset.
            set_sample_group_id: Assign a sample to a group.
        """
        ...

    def set_sample_group_id(self, sample_id: SampleUID, group_id: int) -> None:
        """
        Set the group for a sample.

        Assigns a sample to a group, replacing any existing group assignment.
        Each sample can belong to at most one group at a time.

        Args:
            sample_id (SampleUID): The sample identifier. Can be a string ID,
                integer, or SampleID object.
            group_id (int): The group ID to assign. Obtain this from
                :meth:`get_or_create_group` or from a :class:`Group` object's
                ``id`` property.

        Raises:
            Error: If the sample or group does not exist.

        Examples:
            Assign a sample to the training group:

            >>> train_id = client.get_or_create_group(dataset_id, "train")
            >>> client.set_sample_group_id(sample_id, train_id)

            Batch assign samples to groups:

            >>> train_id = client.get_or_create_group(dataset_id, "train")
            >>> val_id = client.get_or_create_group(dataset_id, "val")
            >>>
            >>> for sample in samples[:800]:  # 80% for training
            ...     client.set_sample_group_id(sample.id, train_id)
            >>> for sample in samples[800:]:  # 20% for validation
            ...     client.set_sample_group_id(sample.id, val_id)

        See Also:
            get_or_create_group: Create or retrieve a group by name.
            groups: List all groups for a dataset.
        """
        ...

    def create_dataset(
        self, project_id: str, name: str, description: Optional[str] = None
    ) -> str:
        """
        Create a new dataset in the specified project.

        Args:
            project_id (str): ID of the project to create the dataset in.
            name (str): Name of the new dataset.
            description (Optional[str]): Optional description for the
                dataset. Defaults to None.

        Returns:
            str: Dataset ID of the newly created dataset.
        """
        ...

    def delete_dataset(self, dataset_id: DatasetUID) -> None:
        """
        Delete a dataset by marking it as deleted.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset
                to delete.
        """
        ...

    def recycle_bin(self) -> List[RecycleBinItem]:
        """
        List every item in the recycle bin that the user can see, most
        recently deleted first.

        Deleted projects, datasets, annotation sets, experiments, training
        sessions and validation sessions count against the organization's
        quota until they are purged with :py:meth:`purge_recycle_bin`.

        Returns:
            List[RecycleBinItem]: The recycle bin contents.
        """
        ...

    def purge_recycle_bin(
        self,
        items: List[
            Union[
                str,
                ProjectID,
                DatasetID,
                AnnotationSetID,
                ExperimentID,
                TrainingSessionID,
                ValidationSessionID,
            ]
        ],
    ) -> None:
        """
        Permanently delete items from the recycle bin, freeing their quota.
        This cannot be undone.

        Items must already be deleted and the user needs write access to
        each. If any item fails either check, nothing is purged.

        Args:
            items: Prefixed ID strings (``"ds-1a"``, such as
                :py:attr:`RecycleBinItem.id`) or ID objects. A bare ``int``
                is rejected because it does not identify the kind of item.

        Example:
            >>> client.delete_dataset(dataset_id)
            >>> client.purge_recycle_bin([dataset_id])
        """
        ...

    def create_annotation_set(
        self,
        dataset_id: DatasetUID,
        name: str,
        description: Optional[str] = None,
    ) -> str:
        """
        Create a new annotation set for the specified dataset.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset to
                create the annotation set in.
            name (str): Name of the new annotation set.
            description (Optional[str]): Optional description for the
                annotation set. Defaults to None.

        Returns:
            str: Annotation set ID of the newly created annotation set.
        """
        ...

    def delete_annotation_set(
        self, annotation_set_id: AnnotationSetUID
    ) -> None:
        """
        Delete an annotation set by marking it as deleted.

        Args:
            annotation_set_id (Union[AnnotationSetID, int, str]): ID of the
                annotation set to delete.
        """
        ...

    def add_annotations_bulk(
        self,
        annotation_set_id: AnnotationSetUID,
        annotations: List[ServerAnnotation],
    ) -> List[dict]:
        """
        Add annotations in bulk to an existing annotation set.

        Unlike ``populate_samples``, this edits already-uploaded samples in
        place via ``annotation.add_bulk`` — each ``ServerAnnotation`` must
        reference an existing ``image_id``.

        Args:
            annotation_set_id: The annotation set to add annotations to.
            annotations: Server-format annotations to add.

        Returns:
            List[dict]: The created annotation records from the server.

        Example:
            >>> # label_id is required for the server to resolve the label;
            >>> # label_name/label_index alone are not honored.
            >>> label_ids = {
            ...     label.name: label.id
            ...     for label in client.labels(dataset_id)
            ... }
            >>> ann = ServerAnnotation(
            ...     annotation_type="box", x=0.1, y=0.1, w=0.2, h=0.2,
            ...     score=1.0, image_id=sample_id.value,
            ...     annotation_set_id=annset_id.value,
            ...     label_id=label_ids["circle"], label_name="circle",
            ... )
            >>> client.add_annotations_bulk(annset_id, [ann])
        """
        ...

    def delete_annotations_bulk(
        self,
        annotation_set_id: AnnotationSetUID,
        annotation_types: List[str],
        sample_ids: List[SampleUID],
    ) -> None:
        """
        Delete annotations in bulk from an existing annotation set.

        Args:
            annotation_set_id: The annotation set to delete annotations from.
            annotation_types: Annotation types to delete (e.g. ["box", "seg"]).
            sample_ids: The samples whose annotations of the given types
                should be deleted.
        """
        ...

    def delete_samples(
        self,
        dataset_id: DatasetUID,
        sample_ids: List[SampleUID],
    ) -> None:
        """
        Delete one or more samples (images) from a dataset.

        Annotations belonging to the deleted samples are removed
        automatically by the server (cascade delete) — no separate step is
        needed. The underlying RPC is asynchronous on the server: it returns
        once the request is accepted, before the delete has actually
        completed. Callers needing to observe the effect must poll
        ``samples()``/``samples_count()``.

        Args:
            dataset_id: The dataset the samples belong to.
            sample_ids: Sample IDs (image IDs) to delete.
        """
        ...

    def download_dataset(
        self,
        dataset_id: DatasetUID,
        groups: List[str] = [],
        types: List[FileType] = [FileType.Image],
        output: str = ".",
        flatten: bool = False,
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> None:
        """
        Download dataset samples matching specified groups and file types.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            groups (List[str]): Dataset groups to include (train, val, etc).
            types (List[FileType]): File types to download.
            output (str): Output directory to save downloaded files.
            flatten (bool): Download all files to output root without sequence
                subdirectories. Sequence frames are named
                ``{sequence_name}_{frame}.{ext}`` either way, so flattening only
                drops the sequence folder.
                Default: False (preserves sequence directory structure).
            progress (Optional[Progress]): Optional progress
                callback. Supports:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to download files from a
                specific tagged state instead of HEAD.

        Progress:
            This operation has two phases with distinct progress reporting:

            1. **Fetching metadata** (status=None): Retrieves
               sample information from the server. Progress
               counts samples fetched.
            2. **Downloading files** (status="Downloading"): Downloads actual
               files to disk. Progress counts samples completed.

            Applications should detect the status change to
            reset their progress bar for the second phase.

        Raises:
            RuntimeError: If types includes FileType.Image and a matched
                          sample has a registered image but no fetchable
                          image URL for it (a dataset integrity problem).
                          Samples with no image at all (e.g. lidar-only or
                          radar-only captures) are unaffected.

        See also:
            ``examples/05_download_dataset.py`` and CLI ``download-dataset``.
        """
        ...

    # -----------------------------------------------------------------
    # Version management
    # -----------------------------------------------------------------

    def version_tag_create(
        self,
        dataset_id: DatasetUID,
        name: str,
        description: Optional[str] = None,
    ) -> VersionTag:
        """
        Create a new version tag for a dataset.

        A version tag captures the current changelog serial and records
        dataset metrics (image count, annotation counts, etc.) at the
        time of creation.

        Args:
            dataset_id: The dataset identifier.
            name: The name for the version tag (e.g., ``"v1.0"``).
            description: Optional description for the tag.

        Returns:
            VersionTag: The newly created version tag.

        Example:
            >>> tag = client.version_tag_create(dataset.id, "v1.0",
            ...     description="Initial release")
        """
        ...

    def version_tag_get(self, dataset_id: DatasetUID, name: str) -> VersionTag:
        """
        Get a specific version tag by name.

        Args:
            dataset_id: The dataset identifier.
            name: The name of the version tag to retrieve.

        Returns:
            VersionTag: The requested version tag.

        Raises:
            Error: If the tag does not exist.
        """
        ...

    def version_tag_list(self, dataset_id: DatasetUID) -> List[VersionTag]:
        """
        List all version tags for a dataset.

        Args:
            dataset_id: The dataset identifier.

        Returns:
            List[VersionTag]: All version tags, ordered by serial.
        """
        ...

    def version_tag_delete(self, dataset_id: DatasetUID, name: str) -> str:
        """
        Delete a version tag.

        Args:
            dataset_id: The dataset identifier.
            name: The name of the version tag to delete.

        Returns:
            str: Confirmation message.

        Raises:
            Error: If the tag does not exist.
        """
        ...

    def version_tag_restore(
        self, dataset_id: DatasetUID, name: str
    ) -> RestoreResult:
        """
        Restore a dataset to the state at a specific version tag.

        This creates new changelog entries that undo changes made after
        the tag was created, effectively rolling back the dataset.

        Args:
            dataset_id: The dataset identifier.
            name: The name of the version tag to restore to.

        Returns:
            RestoreResult: Details of the restore operation including
                counts of restored entities.

        Example:
            >>> result = client.version_tag_restore(dataset.id, "v1.0")
            >>> print(f"Restored {result.restored_counts_images} images")
        """
        ...

    def version_changelog(
        self,
        dataset_id: DatasetUID,
        from_version: Optional[str] = None,
        to_version: Optional[str] = None,
        entity_types: Optional[List[str]] = None,
        limit: Optional[int] = None,
        continue_token: Optional[str] = None,
    ) -> ChangelogResponse:
        """
        Get the changelog for a dataset between two versions.

        Returns a paginated list of changelog entries describing every
        modification to the dataset in the specified range.

        Args:
            dataset_id: The dataset identifier.
            from_version: Optional starting version tag name
                (``None`` = beginning).
            to_version: Optional ending version tag name
                (``None`` = current).
            entity_types: Optional filter for entity types (e.g.,
                ``["image", "annotation"]``).
            limit: Optional limit on the number of entries per page.
            continue_token: Optional continuation token for pagination.

        Returns:
            ChangelogResponse: Paginated changelog entries with
                continuation support.

        Example:
            >>> changelog = client.version_changelog(
            ...     dataset.id,
            ...     from_version="v1.0",
            ...     to_version="v2.0",
            ... )
            >>> for entry in changelog.entries:
            ...     print(f"{entry.operation} {entry.entity_type}")
        """
        ...

    def version_changelog_count(
        self,
        dataset_id: DatasetUID,
        from_version: Optional[str] = None,
        to_version: Optional[str] = None,
        entity_types: Optional[List[str]] = None,
    ) -> int:
        """
        Get the count of changelog entries between two versions.

        Args:
            dataset_id: The dataset identifier.
            from_version: Optional starting version tag name.
            to_version: Optional ending version tag name.
            entity_types: Optional filter for entity types.

        Returns:
            int: The number of changelog entries matching the criteria.
        """
        ...

    def version_current(
        self, dataset_id: DatasetUID
    ) -> VersionCurrentResponse:
        """
        Get the current version information for a dataset.

        Returns the current serial number, all tags, and an optional
        summary of the dataset's current state.

        Args:
            dataset_id: The dataset identifier.

        Returns:
            VersionCurrentResponse: Current version state including
                serial, tags, and summary.

        Example:
            >>> current = client.version_current(dataset.id)
            >>> print(f"Serial: {current.current_serial}")
            >>> if current.latest_tag:
            ...     print(f"Latest tag: {current.latest_tag.name}")
        """
        ...

    def version_summary(self, dataset_id: DatasetUID) -> DatasetSummary:
        """
        Get the version summary for a dataset.

        Returns cached metrics about the dataset's current state
        including image count, annotation counts, and label count.

        Args:
            dataset_id: The dataset identifier.

        Returns:
            DatasetSummary: Summary metrics for the dataset.
        """
        ...

    def version_summary_recalculate(
        self, dataset_id: DatasetUID
    ) -> DatasetSummary:
        """
        Recalculate the version summary for a dataset.

        Forces a fresh calculation of all dataset metrics. Use this
        if the cached summary appears stale.

        Args:
            dataset_id: The dataset identifier.

        Returns:
            DatasetSummary: Freshly calculated summary metrics.
        """
        ...

    def annotation_sets(
        self, dataset_id: DatasetUID, version: Optional[str] = None
    ) -> List[AnnotationSet]:
        """
        Retrieve the annotation sets associated with the specified dataset.

        Args:
            dataset_id (Union[DatasetID, int, str]): Dataset ID.
            version: Optional version tag name to query annotation sets
                at that point in time.

        Returns:
            List[AnnotationSet]: Annotation sets associated with the dataset.
        """
        ...

    def annotation_set(
        self, annotation_set_id: AnnotationSetUID
    ) -> AnnotationSet:
        """
        Retrieve the annotation set with the specified ID.

        Args:
            annotation_set_id (AnnotationSetUID): Annotation set ID.

        Returns:
            AnnotationSet: The requested annotation set.
        """
        ...

    def annotations(
        self,
        annotation_set_id: AnnotationSetUID,
        groups: List[str] = [],
        annotation_types: List[AnnotationType] = [],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> List[Annotation]:
        """
        Get the annotations for the specified annotation set with the
        requested annotation types.  The annotation types are used to filter
        the annotations returned.  The groups parameter is used to filter for
        dataset groups (train, val, test).  Images which do not have any
        annotations are also included in the result as long as they are in the
        requested groups (when specified).

        The result is a vector of Annotations objects which contain the
        full dataset along with the annotations for the specified types.

        To get the annotations as a DataFrame, use the `samples_dataframe`
        method instead.

        Args:
            annotation_set_id (AnnotationSetUID): The ID of the annotation set.
            groups (List[str]): Dataset groups to include.
            annotation_types (List[AnnotationType]): Types of annotations
                                                     to include.
            progress (Optional[Progress]): Optional progress
                callback. Supports:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to query annotations at
                that point in time.

        Progress:
            Reports progress with status=None as samples
            are fetched and processed for their annotations.
            Progress unit is samples processed.

        Returns:
            List[Annotation]: List of annotations.
        """
        ...

    def samples_dataframe(
        self,
        dataset_id: DatasetUID,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        groups: List[str] = [],
        annotation_types: List[AnnotationType] = [],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> DataFrame:
        """
        Get samples as a DataFrame with complete 2025.10 schema.

        This method returns a DataFrame following the EdgeFirst Dataset
        Format 2025.10 specification, including optional metadata columns
        (size, location, pose, degradation) that may be populated from sample
        sensor data. Optional columns (for example ``tracking_id``,
        ``timestamp``, score and flag columns) are present only when at least
        one annotation or sample carries a value.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            annotation_set_id (AnnotationSetUID): Optional annotation set
                                                filter.
            groups (List[str]): Dataset groups to include.
            annotation_types (List[AnnotationType]): Types of annotations to
                                                     include.
            progress (Optional[Progress]): Optional progress
                callback. Supports:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to fetch samples at that
                point in time instead of HEAD.

        Progress:
            Reports progress with status=None as samples
            are fetched from the server in paginated batches.
            Progress unit is samples fetched.

        Returns:
            DataFrame: A Polars DataFrame whose columns are drawn from
                      name, frame, object_id, tracking_id, label,
                      label_index, group, mask, box2d, box3d, size,
                      location, pose, degradation and the other columns
                      described in DATASET_FORMAT.md. Only ``name`` is
                      always present; every other column is omitted when
                      all its values are null.

        See also:
            CLI ``download-annotations`` exports Arrow for ``polars.read_ipc``.
            ``examples/04_polars_dataframe.py``.
        """
        ...

    def update_sample_dimensions(
        self,
        dataset_id: DatasetUID,
        updates: List[tuple[SampleUID, int, int]],
    ) -> int:
        """
        Update image dimensions for existing samples in a dataset.

        Use this when you already know the width and height for each sample
        (for example, from a sidecar manifest or from a local scan of the
        image files). To compute dimensions from the server-hosted images,
        use ``backfill_sample_dimensions`` instead.

        Updates are sent to the server in batches of 500 via the
        ``samples.update_dimensions`` JSON-RPC method.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            updates (List[tuple[SampleUID, int, int]]): List of
                (sample_id, width, height) tuples where sample_id is a
                SampleUID/int/str and width/height are pixel dimensions.

        Returns:
            int: Number of samples successfully updated.

        Example:
            >>> from edgefirst_client import Client
            >>> client = Client()
            >>> updates = [
            ...     ("smpl-abc123", 1920, 1080),
            ...     ("smpl-def456", 1280, 720),
            ... ]
            >>> updated = client.update_sample_dimensions(
            ...     "ds-12345", updates
            ... )
            >>> print(f"Updated {updated} samples")
        """
        ...

    def backfill_sample_dimensions(
        self,
        dataset_id: DatasetUID,
        progress: Optional[Progress] = None,
    ) -> int:
        """
        Backfill missing image dimensions for a dataset.

        Downloads images for samples missing width/height, extracts
        dimensions, and updates the server with the computed values.

        This is a one-time repair operation for legacy datasets uploaded
        before the client extracted dimensions at upload time. Samples
        that already have width/height are skipped; samples whose image
        URL is unavailable, returns a non-success HTTP status, or cannot
        be parsed as a recognized image format are skipped silently.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            progress (Optional[Progress]): Optional progress callback.
                Supports:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with status message

                The ``total`` reported is the number of samples missing
                dimensions (not the full dataset size). ``status`` is the
                literal string ``"Computing dimensions"``.

        Returns:
            int: Number of samples whose dimensions were updated. May be
                less than the progress ``total`` when some samples were
                skipped (missing URL, download failure, unparseable image).

        Example:
            >>> from edgefirst_client import Client
            >>> client = Client()
            >>> updated = client.backfill_sample_dimensions(
            ...     "ds-12345",
            ...     lambda curr, total, status: print(
            ...         f"[{curr}/{total}] {status}"
            ...     ),
            ... )
            >>> print(f"Backfilled {updated} samples")
        """
        ...

    def samples_count(
        self,
        dataset_id: DatasetUID,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        annotation_types: List[AnnotationType] = [],
        groups: List[str] = [],
        types: List[FileType] = [FileType.Image],
        version: Optional[str] = None,
    ) -> SamplesCountResult:
        """
        Count samples in a dataset without fetching them.

        This method returns only the total count of samples matching the
        specified criteria, which is much faster than fetching all samples
        when you only need to know how many exist.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            annotation_set_id (AnnotationSetUID): The ID of the annotation
                                                set to filter by.
            annotation_types (List[AnnotationType]): Types of annotations
                                                        to include.
            groups (List[str]): Dataset groups to include.
            types (List[FileType]): Type of files to include.
            version: Optional version tag name to count samples at that
                point in time.

        Returns:
            SamplesCountResult: Object with total count of matching samples.
        """
        ...

    def sample_names(
        self,
        dataset_id: DatasetUID,
        groups: List[str] = [],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> set[str]:
        """
        Return the set of sample names in a dataset.

        Names are normalised (file extension stripped). This is a
        lightweight alternative to ``samples()`` when only names are needed.

        Args:
            dataset_id: Dataset to query.
            groups: Optional list of group names to filter by. Defaults to
                    all groups.
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Units are sample count. ``status`` is always ``None`` for
                this operation.
            version: Optional version tag name to query sample names at
                that point in time. When omitted, returns names at HEAD.

        Returns:
            set[str]: Set of normalised sample names.

        Raises:
            Error: If the dataset does not exist or the request fails.

        Example:
            >>> names = client.sample_names(
            ...     "ds-12345",
            ...     groups=["train"],
            ...     progress=lambda cur, tot, s: print(f"{cur}/{tot} — {s}")
            ... )
            >>> print(len(names))
        """
        ...

    def samples(
        self,
        dataset_id: DatasetUID,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        annotation_types: List[AnnotationType] = [],
        groups: List[str] = [],
        types: List[FileType] = [FileType.Image],
        progress: Optional[Progress] = None,
        version: Optional[str] = None,
    ) -> List[Sample]:
        """
        Retrieve sample metadata and annotations for a dataset.

        Args:
            dataset_id (Union[DatasetID, int, str]): ID of the dataset.
            annotation_set_id (AnnotationSetUID): The ID of the annotation
                                                set to fetch.
            annotation_types (List[AnnotationType]): Types of annotations
                                                        to include.
            groups (List[str]): Dataset groups to include.
            types (List[FileType]): Type of files to include.
            progress (Optional[Progress]): Optional progress
                callback. Supports:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)
            version: Optional version tag name to query samples at that
                point in time.

        Progress:
            Reports progress with status=None as samples
            are fetched from the server in paginated batches.
            Progress unit is samples fetched.

        Returns:
            List[Sample]: A list of sample objects.
        """
        ...

    def assign_sequence_uuids(
        self, dataset_id: DatasetUID, samples: List[Sample]
    ) -> None:
        """
        Give each sample the sequence UUID of its sequence in a dataset.

        ``populate_samples`` does this itself; call it to know the UUIDs
        before uploading. Studio files a sample under a sequence only when it
        has a sequence UUID, and looks that UUID up across all datasets.
        Within the dataset, a sequence is identified by its name. A
        sample's UUID is kept when it is one of the dataset's sequences or
        the one ``sequence_uuid`` derives from the dataset and the sample's
        sequence name. Otherwise a sample with a sequence name gets the UUID
        of the dataset's sequence of that name, or the derived one when the
        dataset has none, and the replaced UUIDs, such as those of samples
        copied from another dataset, are named in a warning.

        Args:
            dataset_id: The dataset the samples will be uploaded to.
            samples: Samples to update in place.

        Raises:
            RuntimeError: A sample has a sequence UUID that is not one of the
                dataset's sequences and no sequence name. No sample is
                changed.
        """
        ...

    def populate_samples(
        self,
        dataset_id: DatasetUID,
        annotation_set_id: AnnotationSetUID,
        samples: List[Sample],
        progress: Optional[Progress] = None,
    ) -> List[SamplesPopulateResult]:
        """
        Populate samples into a dataset with automatic file uploads.

        This method creates new samples in the specified dataset and
        automatically uploads their associated files (images, LiDAR, etc.)
        to S3 using presigned URLs.

        The server will auto-generate UUIDs and extract image dimensions
        for samples that don't have them specified.

        Args:
            dataset_id: ID of the dataset to populate
            annotation_set_id: ID of the annotation set for sample
                              annotations
            samples: List of Sample objects to create (with files
                    and annotations)
            progress: Optional progress callback. Supports two signatures:
                - ``callback(current, total)`` - basic progress
                - ``callback(current, total, status)`` - with
                  status message (v2.8.0+)

        Progress:
            Reports progress with status=None as each
            sample's files are uploaded. Progress unit is
            samples (not individual files). Each sample may
            contain multiple files (image, lidar, radar,
            etc.) which are all uploaded before the sample
            is counted as complete.

        Returns:
            List[SamplesPopulateResult]: List of results with UUIDs
                                        and presigned URLs

        Note:
            Annotations with ``ignore`` or ``exclude`` set to True are removed
            before upload, because EdgeFirst Studio does not store these flags
            yet. Labels used only by removed annotations are not created. A
            single warning with the count is logged.

            Each image is stored under the sample's ``image_name`` when set
            (see ``Sample.set_image_name``), otherwise under its file name,
            in its sequence's folder. Within a dataset a sequence is
            identified by its name: each sample is given the sequence UUID
            of its sequence name in this dataset, so uploads of that name
            join one sequence, even samples from a different recording, as
            when merging datasets. Give such sequences distinct names, for
            example with a prefix for their source, to keep them apart. A
            sequence UUID that is not one of the
            dataset's sequences, such as one copied from another dataset, is
            replaced and named in a warning, or raises an error when the
            sample has no sequence name. Two samples with the same name in
            one folder, or two files with the same name in one sample, raise
            an error before anything is uploaded. Samples that Studio skips
            because the name is already in the dataset are reported in a
            warning.

        Example:
            >>> from edgefirst_client import (
            ...     Client, Sample, SampleFile, Annotation, Box2d
            ... )
            >>> client = Client()
            >>> sample = Sample()
            >>> sample.set_image_name("test.png")
            >>> sample.add_file(SampleFile("image", "path/to/test.png"))
            >>> annotation = Annotation()
            >>> annotation.set_label("car")
            >>> annotation.set_box2d(Box2d(10.0, 20.0, 100.0, 50.0))
            >>> sample.add_annotation(annotation)
            >>> results = client.populate_samples(
            ...     dataset_id,
            ...     annotation_set_id,
            ...     [sample],
            ...     lambda curr, total: print(f"{curr}/{total}")
            ... )

        See also:
            ``examples/06_create_annotations.py``.
        """
        ...

    def populate_samples_with_concurrency(
        self,
        dataset_id: DatasetUID,
        samples: List[Sample],
        annotation_set_id: AnnotationSetUID | None = None,
        progress: Optional[Progress] = None,
        concurrency: int | None = None,
    ) -> List[SamplesPopulateResult]:
        """
        Populate samples with configurable upload concurrency.

        Identical to ``populate_samples`` but exposes the ``concurrency``
        knob that controls how many S3 file uploads run in parallel.
        The default (``None``) uses the server-side maximum (32).

        Also accepts an optional ``annotation_set_id`` (vs. required in
        ``populate_samples``).

        Args:
            dataset_id: Target dataset.
            samples: List of Sample objects to create.
            annotation_set_id: Optional annotation set for sample annotations.
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Unit is samples (not bytes). ``status`` is always ``None``
                for this operation.
            concurrency: Max parallel S3 uploads. ``None`` uses the default
                         (32). Lower values reduce memory pressure on
                         constrained hosts.

        Returns:
            List[SamplesPopulateResult]: Results with UUIDs and presigned URLs.

        Note:
            Annotations with ``ignore`` or ``exclude`` set to True are removed
            before upload, because EdgeFirst Studio does not store these flags
            yet. Labels used only by removed annotations are not created. A
            single warning with the count is logged.

            Each image is stored under the sample's ``image_name`` when set
            (see ``Sample.set_image_name``), otherwise under its file name,
            in its sequence's folder. Within a dataset a sequence is
            identified by its name: each sample is given the sequence UUID
            of its sequence name in this dataset, so uploads of that name
            join one sequence, even samples from a different recording, as
            when merging datasets. Give such sequences distinct names, for
            example with a prefix for their source, to keep them apart. A
            sequence UUID that is not one of the
            dataset's sequences, such as one copied from another dataset, is
            replaced and named in a warning, or raises an error when the
            sample has no sequence name. Two samples with the same name in
            one folder, or two files with the same name in one sample, raise
            an error before anything is uploaded. Samples that Studio skips
            because the name is already in the dataset are reported in a
            warning.

        Raises:
            Error: If the dataset does not exist or upload fails.

        Example:
            >>> results = client.populate_samples_with_concurrency(
            ...     "ds-12345",
            ...     samples,
            ...     concurrency=8,
            ...     progress=lambda cur, tot, s: print(f"{cur}/{tot} — {s}")
            ... )
        """
        ...

    def experiments(
        self, project_id: ProjectUID, name: Optional[str] = None
    ) -> List[Experiment]:
        """
        Returns a list of experiments available to the user.  The experiments
        are returned as a vector of Experiment objects.  Experiments provide a
        method of organizing training and validation sessions together and are
        akin to an Experiment in MLFlow terminology.  Each experiment can have
        multiple trainer sessions associated with it, these would be akin to
        runs in MLFlow terminology.

        Args:
            project_id (ProjectUID): The project ID for which to list
                experiments.
            name (Optional[str]): The name of the experiment to filter by.

        Returns:
            List[Experiment]: A list of Experiment objects
                              associated with the project.

        Raises:
            Error: If the server request fails.
        """
        ...

    def experiment(self, experiment_id: ExperimentUID) -> Experiment:
        """
        Return the experiment with the specified experiment ID.  If the
        experiment does not exist, an error is returned.

        Args:
            experiment_id (ExperimentUID): The ID of the experiment to fetch.

        Returns:
            Experiment: The Experiment object corresponding to the given ID.

        Raises:
            Error: If the experiment does not exist or request fails.
        """
        ...

    def training_sessions(
        self, experiment_id: ExperimentUID, name: Optional[str] = None
    ) -> List[TrainingSession]:
        """
        Returns a list of trainer sessions available to the user.  The trainer
        sessions are returned as a vector of TrainingSession objects.  Trainer
        sessions are akin to runs in MLFlow terminology.  These represent an
        actual training session which will produce metrics and model artifacts.

        Args:
            experiment_id (ExperimentUID): The ID of the experiment.
            name (Optional[str]): The name of the trainer session to filter by.

        Returns:
            List[TrainingSession]: A list of trainer sessions
                                  under the experiment.

        Raises:
            Error: If the request fails.
        """
        ...

    def training_session(
        self, training_session_id: TrainingSessionUID
    ) -> TrainingSession:
        """
        Return the training session with the specified training session ID.  If
        the training session does not exist, an error is returned.

        Args:
            training_session_id (TrainingSessionUID): The training session ID.

        Returns:
            TrainingSession: The training session with the specified ID.

        Raises:
            Error: If the session does not exist or the request fails.
        """
        ...

    def validation_sessions(
        self, project_id: ProjectUID
    ) -> List[ValidationSession]:
        """
        Returns a list of validation sessions associated with the specified
        project.

        Args:
            project_id (ProjectUID): The project ID to retrieve validation
                sessions for.

        Returns:
            List[ValidationSession]: A list of validation session objects.

        Raises:
            Error: If the request fails.
        """
        ...

    def validation_session(
        self, session_id: ValidationSessionUID
    ) -> ValidationSession:
        """Return the validation session with the specified ID.

        Args:
            session_id (ValidationSessionUID): The validation session ID.

        Returns:
            ValidationSession: The validation session with the specified ID.

        Raises:
            Error: If the validation session does not exist or the request
                   fails.
        """
        ...

    def start_validation_session(
        self,
        project_id: ProjectUID,
        name: str,
        training_session_id: TrainingSessionUID,
        model_file: str,
        val_type: str,
        params: Dict[str, Any] = {},
        is_local: bool = False,
        is_kubernetes: bool = False,
        description: Optional[str] = None,
        dataset_id: Optional[DatasetUID] = None,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        snapshot_id: Optional[SnapshotUID] = None,
    ) -> "NewValidationSession":
        """Create a new validation session (Studio ``cloud.server.start``).

        Pass ``is_local=True`` to create a **user-managed** session: the
        DB row is created and the session is fully usable for data
        uploads / downloads / metric updates, but no EC2 instance is
        provisioned and no automated validator pipeline runs. That is
        the mode the integration tests use — the caller is responsible
        for cleanup via :py:meth:`delete_validation_sessions`.

        Args:
            project_id: Project that owns the new session.
            name: Session display name.
            training_session_id: Source training session (the session
                being validated).
            model_file: Path/name of the model artifact relative to the
                training session's artifacts.
            val_type: Validator schema name, e.g. ``"modelpack"``.
            params: Inner ``params.params`` dict the validator schema
                consumes; pass an empty dict for the default config.
            is_local: ``True`` for a user-managed session with no cloud
                EC2/Kubernetes provisioning.
            is_kubernetes: ``True`` to route the session to a Kubernetes
                worker pool instead of EC2.
            description: Optional session description.
            dataset_id: Validation dataset id (one of dataset_id+
                annotation_set_id *or* snapshot_id is required).
            annotation_set_id: Annotation set on the dataset to validate
                against.
            snapshot_id: Snapshot id (alternative to dataset_id/
                annotation_set_id when the validator runs against a
                frozen snapshot).

        Returns:
            NewValidationSession: Backing task id and the freshly-minted
            ``ValidationSessionID``.

        Raises:
            Error: ``RpcError(101, ...)`` if a referenced entity is
                missing; ``PermissionDenied`` if the caller can't write
                to the target project.
        """
        ...

    def delete_validation_sessions(
        self, session_ids: List[ValidationSessionUID]
    ) -> None:
        """Delete one or more validation sessions
        (Studio ``validate.session.delete``).

        Idempotent against already-deleted ids on the server side.
        Only the validation sessions are removed; the parent training
        session is never affected.

        Args:
            session_ids: Sessions to remove; each accepts the
                :py:data:`ValidationSessionUID` typing.

        Raises:
            Error: ``PermissionDenied`` if the caller lacks the
                ``TrainerWrite`` permission on at least one session.
        """
        ...

    def delete_training_sessions(
        self, session_ids: List[TrainingSessionUID]
    ) -> None:
        """Delete one or more training sessions
        (Studio ``trainer.session.delete``).

        **The server cascades this delete**: validation sessions
        attached to the deleted training sessions are removed as well,
        along with artifacts and checkpoints.

        Args:
            session_ids: Sessions to remove; each accepts the
                :py:data:`TrainingSessionUID` typing.

        Raises:
            Error: If a session id cannot be resolved or the request
                fails.
        """
        ...

    def update_training_session(
        self,
        session_id: TrainingSessionUID,
        name: Optional[str] = None,
        description: Optional[str] = None,
    ) -> TrainingSession:
        """Update the name and/or description of a training session.

        Fields left as ``None`` are not modified; at least one must be
        provided.

        Args:
            session_id: The training session to update.
            name: New session name.
            description: New session description.

        Returns:
            TrainingSession: The refreshed session after the update.

        Raises:
            Error: ``InvalidParameters`` when both ``name`` and
                ``description`` are ``None`` (no request is made);
                ``PermissionDenied`` if the caller lacks the
                ``TrainerWrite`` permission on the session.
        """
        ...

    def update_validation_session(
        self,
        session_id: ValidationSessionUID,
        name: Optional[str] = None,
        description: Optional[str] = None,
    ) -> ValidationSession:
        """Update the name and/or description of a validation session.

        Fields left as ``None`` are not modified; at least one must be
        provided. Renaming a validation session also renames its
        associated background task on the server.

        Args:
            session_id: The validation session to update.
            name: New session name.
            description: New session description.

        Returns:
            ValidationSession: The refreshed session after the update.

        Raises:
            Error: ``InvalidParameters`` when both ``name`` and
                ``description`` are ``None`` (no request is made);
                ``PermissionDenied`` if the caller lacks the
                ``TrainerWrite`` permission on the session.
        """
        ...

    def trainer_schemas(self) -> List[TrainerSchemaInfo]:
        """List the trainer types available on the server.

        Deprecated: use :py:meth:`apps` and :py:meth:`app`. Emits a
        ``DeprecationWarning``.

        Returns:
            List[TrainerSchemaInfo]: The trainer type catalog.

        Raises:
            Error: If the request fails.
        """
        ...

    def trainer_schema(self, schema_type: str) -> List[SchemaField]:
        """Fetch the parameter schema for a specific trainer type.

        Deprecated: use :py:meth:`app` and ``App.schema.parameters()``.
        Emits a ``DeprecationWarning``.

        Args:
            schema_type: Trainer schema type from
                :py:meth:`trainer_schemas`.

        Returns:
            List[SchemaField]: The parameter field descriptors.

        Raises:
            Error: If the schema type is unknown or the request fails.
        """
        ...

    def apps(self, app_type: Optional[str] = None) -> List[App]:
        """List Studio apps.

        Args:
            app_type: App type to filter on (e.g. ``"trainer"``), or
                ``None`` for every app.

        Returns:
            List[App]: The matching apps.

        Raises:
            Error: If the request fails.
        """
        ...

    def app(self, name: str) -> App:
        """Fetch an app by exact name or short name.

        A short name such as ``"ultralytics"`` resolves to the unique
        trainer app whose name ends with ``-ultralytics``.

        Args:
            name: App name or short name.

        Returns:
            App: The app, including its parameter schema.

        Raises:
            Error: ``InvalidParameters`` if no app or several apps
                match; otherwise if the request fails.
        """
        ...

    def validator_schemas(self) -> List[ValidatorSchema]:
        """List the validator schemas available on the server.

        Each schema carries its parameter field descriptors inline;
        select the schema whose ``schema_type`` matches the model's
        trainer type.

        Returns:
            List[ValidatorSchema]: The validator schema catalog.

        Raises:
            Error: If the request fails.
        """
        ...

    def start_training_session(
        self,
        project_id: ProjectUID,
        name: str,
        experiment_id: ExperimentUID,
        trainer_type: str,
        dataset_id: DatasetUID,
        annotation_set_id: AnnotationSetUID,
        params: Dict[str, Any] = {},
        tag_name: Optional[str] = None,
        train_group: Optional[str] = None,
        val_group: Optional[str] = None,
        session_name: Optional[str] = None,
        session_description: Optional[str] = None,
        weights_session: Optional[TrainingSessionUID] = None,
        is_local: bool = False,
        is_kubernetes: bool = False,
        weights_artifact: Optional[str] = None,
    ) -> "NewTrainingSession":
        """Launch a new training session.

        Studio runs the session on its cloud runner by default, with
        ``trainer_type`` naming the app to run. The session trains on a
        single dataset using group-based train/validation splits.

        Pass ``is_local=True`` to create a **user-managed** session:
        Studio records the session but schedules nothing; the caller
        runs the training loop and uploads artifacts/metrics. Cleanup
        is via :py:meth:`delete_training_sessions`.

        Returns as soon as the session is launched. Poll the returned
        ``task_id`` with :py:meth:`task_info` for status and per-stage
        progress.

        Args:
            project_id: Project owning the experiment and dataset.
            name: Name for the training task.
            experiment_id: Experiment the session belongs to.
            trainer_type: Name of the app to run, from :py:meth:`apps`
                (e.g. ``"modelpack"``).
            dataset_id: Dataset to train on.
            annotation_set_id: Annotation set providing the
                ground-truth labels.
            params: Dict of dotted parameter path to value, e.g.
                ``{"trainer.train.epochs": 100}``, with Python scalars
                or strings as values. A Studio-managed launch checks
                them against the app's schema and fills unset
                parameters with its defaults; see :py:meth:`app` for
                the accepted paths. A user-managed launch only nests
                the dotted paths into objects.
            tag_name: Dataset tag to train against. Defaults to the
                dataset's latest version tag, or the dataset's current
                state when it has no tags; ``""`` selects the current
                state.
            train_group: Training split group name; defaults to
                ``"train"``.
            val_group: Validation split group name; defaults to
                ``"val"``.
            session_name: Optional display name for the session.
            session_description: Optional session description.
            weights_session: Optional source training session for
                transfer-learning weights.
            is_local: ``True`` for a user-managed session that Studio
                records but does not schedule.
            is_kubernetes: Not supported by any Studio server; ``True``
                is refused.
            weights_artifact: Name of the artifact to load from
                ``weights_session``.

        Returns:
            NewTrainingSession: Backing task id and the freshly-minted
            ``TrainingSessionID``.

        Raises:
            ParameterValidationError: The launch failed validation;
                ``issues`` lists every problem: malformed or
                conflicting ``params`` paths and, for a Studio-managed
                launch, invalid parameters and failed Studio checks of
                the experiment, project, dataset, annotation set,
                groups, tag and weights. Nothing is submitted.
            ValueError: ``is_kubernetes`` is set, or the
                ``trainer_type`` of a Studio-managed launch matches no
                app or several apps.
            Error: ``PermissionDenied`` if the caller can't write to
                the target project; otherwise if a request fails.
        """
        ...

    def preview_training_session(
        self,
        project_id: ProjectUID,
        name: str,
        experiment_id: ExperimentUID,
        trainer_type: str,
        dataset_id: DatasetUID,
        annotation_set_id: AnnotationSetUID,
        params: Dict[str, Any] = {},
        tag_name: Optional[str] = None,
        train_group: Optional[str] = None,
        val_group: Optional[str] = None,
        session_name: Optional[str] = None,
        session_description: Optional[str] = None,
        weights_session: Optional[TrainingSessionUID] = None,
        is_local: bool = False,
        is_kubernetes: bool = False,
        weights_artifact: Optional[str] = None,
    ) -> TrainingLaunchPlan:
        """Validate a training launch without submitting it.

        Takes the same arguments as :py:meth:`start_training_session`
        and runs the same checks.

        Args:
            project_id: Project owning the experiment and dataset.
            name: Name for the training task.
            experiment_id: Experiment the session belongs to.
            trainer_type: Name of the app to run, from :py:meth:`apps`
                (e.g. ``"modelpack"``).
            dataset_id: Dataset to train on.
            annotation_set_id: Annotation set providing the
                ground-truth labels.
            params: Dict of dotted parameter path to value, e.g.
                ``{"trainer.train.epochs": 100}``, with Python scalars
                or strings as values. A Studio-managed launch checks
                them against the app's schema and fills unset
                parameters with its defaults; see :py:meth:`app` for
                the accepted paths. A user-managed launch only nests
                the dotted paths into objects.
            tag_name: Dataset tag to train against. Defaults to the
                dataset's latest version tag, or the dataset's current
                state when it has no tags; ``""`` selects the current
                state.
            train_group: Training split group name; defaults to
                ``"train"``.
            val_group: Validation split group name; defaults to
                ``"val"``.
            session_name: Optional display name for the session.
            session_description: Optional session description.
            weights_session: Optional source training session for
                transfer-learning weights.
            is_local: ``True`` for a user-managed session that Studio
                records but does not schedule.
            is_kubernetes: Not supported by any Studio server; ``True``
                is refused.
            weights_artifact: Name of the artifact to load from
                ``weights_session``.

        Returns:
            TrainingLaunchPlan: The exact request the launch would
            submit, the resolved dataset tag and any warnings.

        Raises:
            ParameterValidationError: The launch failed validation;
                ``issues`` lists every problem, as for
                :py:meth:`start_training_session`.
            ValueError: ``is_kubernetes`` is set, or the
                ``trainer_type`` of a Studio-managed launch matches no
                app or several apps.
            Error: If a request fails.
        """
        ...

    def snapshots(self) -> List[Snapshot]:
        """
        Returns a list of all snapshots available to the user.

        Returns:
            List[Snapshot]: A list of snapshot objects.

        Raises:
            Error: If the request fails.
        """
        ...

    def snapshot(self, snapshot_id: SnapshotUID) -> Snapshot:
        """
        Returns the snapshot with the specified ID.

        Args:
            snapshot_id (SnapshotUID): The snapshot ID.

        Returns:
            Snapshot: The snapshot object.

        Raises:
            Error: If the snapshot does not exist or the request fails.
        """
        ...

    def create_snapshot(
        self,
        path: str,
        progress: Optional[Progress] = None,
    ) -> Snapshot:
        """
        Create a new snapshot from an MCAP file or EdgeFirst Dataset directory.

        Args:
            path: Local path to an MCAP file or a directory containing
                  EdgeFirst Dataset Format files (Arrow/ZIP pairs).
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Units are bytes. ``status`` is always ``None`` for this
                operation (single-phase byte-level progress).

        Returns:
            Snapshot: The created snapshot with ID, description, status, and
                     creation timestamp.

        Raises:
            Error: If the path does not exist, the format is invalid,
                   or the upload fails.

        Example:
            >>> snapshot = client.create_snapshot(
            ...     "data.mcap",
            ...     lambda cur, tot, s: print(f"{cur}/{tot} bytes — {s}")
            ... )
        """
        ...

    def create_snapshot_edgefirst_format(
        self,
        arrow_path: str,
        zip_path: str,
        description: str | None = None,
        progress: Optional[Progress] = None,
    ) -> Snapshot:
        """
        Create a snapshot directly from EdgeFirst Dataset Format files.

        Uploads an Arrow annotations file and a ZIP media archive as a new
        snapshot. This is faster than ``create_snapshot`` when you already
        have EDF files and want to avoid MCAP conversion.

        Args:
            arrow_path: Local path to the ``.arrow`` annotations file.
            zip_path: Local path to the ``.zip`` media archive.
            description: Optional snapshot description. Defaults to the
                         Arrow file stem if not provided.
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Units are bytes (combined across both files). ``status`` is
                always ``None`` for this operation (single-phase byte-level
                progress).

        Returns:
            Snapshot: The created snapshot with ID, description, status, and
                     creation timestamp.

        Raises:
            Error: If either file does not exist, the format is invalid,
                   or the upload fails.

        Example:
            >>> snapshot = client.create_snapshot_edgefirst_format(
            ...     "dataset.arrow",
            ...     "dataset.zip",
            ...     description="Training batch 42",
            ...     progress=lambda c, t, s: print(f"{c}/{t} bytes — {s}"),
            ... )
        """
        ...

    def download_snapshot(
        self,
        snapshot_id: SnapshotUID,
        output: str,
        progress: Optional[Progress] = None,
    ) -> None:
        """
        Download a snapshot from EdgeFirst Studio to local storage.

        Args:
            snapshot_id: The snapshot ID to download (e.g., ``"ss-abc123"``).
            output: Local directory path to save the downloaded files.
            progress: Optional callback. Signatures supported:

                - ``callback(current, total)``
                - ``callback(current, total, status)`` (v2.8.0+)

                Units are bytes. ``status`` is always ``None`` for this
                operation (single-phase byte-level progress). Providing a
                progress callback does **not** affect timeout configuration.

        **Timeout:** Snapshot downloads use the bulk HTTP client with an idle
        per-chunk ``EDGEFIRST_READ_TIMEOUT`` (default 120 seconds). Bytes
        arriving reset the timer, so healthy large downloads are not
        interrupted. If the connection can stall longer than that idle window,
        set ``EDGEFIRST_READ_TIMEOUT`` (integer seconds) before creating the
        client, e.g. ``EDGEFIRST_READ_TIMEOUT=600``. Do **not** raise
        ``EDGEFIRST_TIMEOUT`` for snapshot downloads — that env var only
        applies to fast metadata API calls.

        Raises:
            Error: If the snapshot does not exist, the download fails, or the
                request times out.

        Example:
            >>> client.download_snapshot(
            ...     "ss-abc123",
            ...     "./output",
            ...     lambda cur, tot, s: print(f"{cur}/{tot} bytes"),
            ... )
        """
        ...

    def restore_snapshot(
        self,
        project_id: ProjectUID,
        snapshot_id: SnapshotUID,
        topics: Optional[List[str]] = None,
        autolabel: Optional[List[str]] = None,
        autodepth: bool = False,
        dataset_name: Optional[str] = None,
        dataset_description: Optional[str] = None,
        *,
        dataset_id: Optional[DatasetUID] = None,
        annotation_set_id: Optional[AnnotationSetUID] = None,
        preferred_topic: Optional[str] = None,
        fps: Optional[int] = None,
        model_session: Optional[TrainingSessionUID] = None,
        model_artifact: Optional[str] = None,
    ) -> "SnapshotRestoreResult":
        """
        Restore a snapshot (an MCAP file or an EdgeFirst Dataset) into a
        dataset of the project.

        The restore runs as a background task: this call starts it and
        returns the destination and the task ID; follow the task with
        :meth:`Client.task_info`. For an MCAP snapshot the import can
        auto-annotate the samples with the COCO model (AGTG) or with a
        training session's ONNX model, generate depth maps, and select the
        topic kinds, driving topic and FPS.

        The arguments up to ``dataset_description`` keep their positions; the
        others are keyword-only. Studio servers before 4.7.2 ignore
        ``topics``, ``preferred_topic``, ``model_session`` and
        ``model_artifact``.

        Args:
            project_id (ProjectUID): The project to restore into.
            snapshot_id (SnapshotUID): The snapshot to restore.
            topics: Topic kinds to import: ``camera_jpeg``, ``camera_h264``,
                ``radar_pcd``, ``radar_cube``, ``lidar_pcd``,
                ``lidar_depth_map``, ``lidar_reflect_map``, ``pose``,
                ``location``. None or empty imports every kind. A kind is not
                an MCAP topic path.
            autolabel: COCO class labels to auto-annotate. None or empty
                imports the annotations stored in the snapshot.
            autodepth: Whether to generate depth maps (Maivin/Raivin cameras
                only).
            dataset_name: Name for a new dataset. None or empty names it
                after the snapshot file. A non-empty name cannot be combined
                with ``dataset_id``.
            dataset_description: Description for a new dataset. None or empty
                uses the server's default. A non-empty description cannot be
                combined with ``dataset_id``.
            dataset_id: Existing dataset to import into (default: a new
                dataset).
            annotation_set_id: Annotation set of ``dataset_id`` to import into
                (default: a new annotation set named "annotations"). Requires
                ``dataset_id``.
            preferred_topic: MCAP topic path that drives the output, one sample
                per kept message, for example ``"/camera/h264"``. None or empty
                picks the H.264 topic, then the JPEG topic, then the topic with
                the most messages. The restore task fails with
                ``PreferredTopicNotFound`` if the topic is not in the MCAP.
            fps: Frames per second to import. None or 0 imports at the FPS
                recorded in the MCAP; Studio servers before 4.7.2 import at 1
                FPS unless an FPS above 0 is given.
            model_session: Training session whose ONNX model auto-annotates
                the import. Requires ``model_artifact``; cannot be combined
                with ``autolabel``.
            model_artifact: ONNX artifact of ``model_session``, for example
                ``"model.fp32.onnx"``. Requires ``model_session``.

        Returns:
            :class:`SnapshotRestoreResult` with the destination dataset,
            annotation set and restore task.

        Raises:
            ValueError: For a malformed ID, an empty COCO label or model
                artifact, an empty entry or a topic path in ``topics``, a
                negative ``fps``, an annotation set that is not in
                ``dataset_id``, or a combination of options described above
                as not allowed. No restore is requested.
            TypeError: For an ID that is not a str, an int or an ID object.
            RuntimeError: If the server rejects the restore, for example when
                the snapshot does not exist.

        Example:
            >>> client = Client()
            >>> result = client.restore_snapshot(
            ...     "p-1",
            ...     "ss-abc123",
            ...     autolabel=["person", "car"],
            ...     autodepth=True,
            ...     dataset_name="Highway Dataset",
            ...     dataset_description="Collected on I-95",
            ... )
            >>> print(result.dataset_id, result.task_id)
            >>> result = client.restore_snapshot(
            ...     "p-1",
            ...     "ss-abc123",
            ...     dataset_id="ds-12",
            ...     annotation_set_id="as-34",
            ...     model_session="t-56",
            ...     model_artifact="model.fp32.onnx",
            ...     fps=2,
            ... )
        """
        ...

    def create_snapshot_from_dataset(
        self,
        dataset_id: DatasetUID,
        description: str,
        annotation_set_id: AnnotationSetUID | None = None,
    ) -> "SnapshotFromDatasetResult":
        """
        Create a snapshot from an existing dataset on the server.

        Triggers server-side snapshot generation which exports the dataset's
        images and annotations into a downloadable EdgeFirst Dataset Format.

        This is the inverse of `restore_snapshot` - while restore creates a
        dataset from a snapshot, this method creates a snapshot from a dataset.

        Args:
            dataset_id (DatasetUID): The dataset ID to create snapshot from.
            description (str): Description for the created snapshot.
            annotation_set_id (AnnotationSetUID | None): Optional annotation
                set ID. If not provided, uses the "annotations" set or first
                available.

        Returns:
            SnapshotFromDatasetResult: Result containing the snapshot ID and
                task ID for monitoring progress.

        Raises:
            Error: If the dataset doesn't exist, user lacks permission, or
                the request fails.

        Example:
            >>> client = Client()
            >>> result = client.create_snapshot_from_dataset(
            ...     "ds-12345", "My Backup"
            ... )
            >>> print(f"Created snapshot: {result.id}")
            >>> if result.task_id:
            ...     # Monitor the creation task
            ...     client.task(result.task_id, monitor=True)
        """
        ...

    def delete_snapshot(self, snapshot_id: SnapshotUID) -> None:
        """
        Delete a snapshot from EdgeFirst Studio.

        Permanently removes a snapshot and its associated data. This operation
        cannot be undone.

        Args:
            snapshot_id (SnapshotUID): The snapshot ID to delete.

        Raises:
            Error: If the snapshot doesn't exist, user lacks permission, or the
                   request fails.
        """
        ...

    def artifacts(
        self, training_session_id: TrainingSessionUID
    ) -> List[Artifact]:
        """
        List the artifacts for the specified training session.  The artifacts
        are returned as a vector of strings.

        Args:
            training_session_id (TrainingSessionUID): The training session ID.

        Returns:
            List[Artifact]: A list of artifact objects
                            generated by the session.

        Raises:
            Error: If the request fails.
        """
        ...

    def download_artifact(
        self,
        training_session_id: TrainingSessionUID,
        modelname: str,
        filename: Optional[Union[str, Path]] = None,
        progress: Optional[Progress] = None,
    ) -> None:
        """
        Download the model artifact for the specified trainer session to the
        specified file path.  A progress callback can be provided to monitor
        the progress of the download over a watch channel.

        Args:
            training_session_id (TrainingSessionUID): ID of the trainer
                session the model belongs to.
            modelname (str): Name of the model file to download.
            filename (Optional[Union[str, Path]]): Local file path to save
                                       the downloaded artifact.  Accepts a
                                       ``str`` or ``pathlib.Path``. If not
                                       specified, the modelname is used as
                                       the filename.
            progress (Optional[Progress]): Optional progress callback.

        Progress:
            Reports progress with status=None as file data
            is received. Progress unit is bytes downloaded.
            Total is determined from the HTTP
            Content-Length header (may be 0 if server doesn't provide it).

        Raises:
            Error: If the download fails or cannot be written to disk.
        """
        ...

    def download_checkpoint(
        self,
        training_session_id: TrainingSessionUID,
        checkpoint: str,
        filename: Optional[Union[str, Path]] = None,
        progress: Optional[Progress] = None,
    ) -> None:
        """
        Download the checkpoint file for the specified trainer session to the
        specified file path.  A progress callback can be provided to monitor
        the progress of the download over a watch channel.

        Args:
            training_session_id (TrainingSessionUID): ID of the trainer
                session the checkpoint belongs to.
            checkpoint (str): Name of the checkpoint file to download.
            filename (Optional[Union[str, Path]]): Local file path to save
                                       the downloaded checkpoint. Accepts a
                                       ``str`` or ``pathlib.Path``. If not
                                       specified, the checkpoint name is
                                       used as the filename.
            progress (Optional[Progress]): Optional progress callback.

        Progress:
            Reports progress with status=None as file data
            is received. Progress unit is bytes downloaded.
            Total is determined from the HTTP
            Content-Length header (may be 0 if server doesn't provide it).

        Raises:
            Error: If the download fails or cannot be written to disk.
        """
        ...

    def tasks(
        self,
        name: Optional[str] = None,
        workflow: Optional[str] = None,
        status: Optional[str] = None,
        manager: Optional[str] = None,
    ) -> List[Task]:
        """
        Returns a list of tasks available to the user.  The tasks are returned
        as a vector of Task objects.  Tasks represent some workflow within
        EdgeFirst Studio such as trainer or validation sessions.  The managers
        represent where the task is run such as cloud, or user-managed, or
        kubernetes for on-premise installations.

        Args:
            name (Optional[str]): Task name filter (client-side substring).
            workflow (Optional[str]): Workflow type filter. Values: "trainer",
                "validation", "snapshot-create", "snapshot-restore", "copyds",
                "upload", "auto-ann", "auto-seg", "aigt", "import", "export",
                "convertor", "twostage".
            status (Optional[str]): Status filter ("running", "complete", etc).
            manager (Optional[str]): Manager filter ("aws", "user", etc).

        Returns:
            List[Task]: A list of Task objects.

        Raises:
            Error: If the server request fails.
        """
        ...

    def task_info(self, task_id: TaskUID) -> TaskInfo:
        """
        Returns detailed information about a specific task.

        Args:
            task_id (Union[TaskID, int, str]): The ID of the task to retrieve.

        Returns:
            TaskInfo: The TaskInfo object containing detailed information.

        Raises:
            Error: If the task does not exist or the request fails.
        """
        ...

    def task_status(self, task_id: TaskUID, status: str) -> Task:
        """
        Updates the task status.

        Args:
            task_id (Union[TaskID, int, str]): The ID of the task to update.
            status (str): The new status to set for the task.

        Returns:
            Task: The updated Task object.

        Raises:
            Error: If the task does not exist or the request fails.
        """
        ...

    def set_stages(
        self, task_id: TaskUID, stages: List[Tuple[str, str]]
    ) -> None:
        """
        Configures the task stages.  Stages are used to show various steps in
        the task execution process.

        Args:
            task_id (Union[TaskID, int, str]): The ID of the task to update.
            stages (List[Tuple[str, str]]): A list of (name, description)
                tuples representing the new stages for the task.

        Returns:
            None

        Raises:
            Error: If the task does not exist or the request fails.
        """
        ...

    def update_stage(
        self,
        task_id: TaskUID,
        stage: str,
        status: str,
        message: str,
        percentage: int,
    ) -> None:
        """
        Updates a specific stage of a task.

        Args:
            task_id (Union[TaskID, int, str]): The ID of the task to update.
            stage (str): The name of the stage to update.
            status (str): The new status of the stage.
            message (str): A message describing the current state of the stage.
            percentage (int): The completion percentage of the stage (0-100).

        Returns:
            None

        Raises:
            Error: If the task or stage does not exist or the request fails.
        """
        ...

    def job_run(
        self,
        app_name: str,
        job_name: str,
        env: Optional[Dict[str, str]] = None,
        data: Optional[Dict[str, Parameter]] = None,
    ) -> Job:
        """
        Launch a job (app run) on EdgeFirst Studio.

        Args:
            app_name (str): The app code to run
                (e.g. ``"edgefirst-validator"``).
            job_name (str): A user-supplied label for this job run.
            env (Optional[Dict[str, str]]): Optional environment variables to
                pass to the job.
            data (Optional[Dict[str, Parameter]]): Optional data parameters for
                the job (arbitrary JSON via ``Parameter``).

        Returns:
            Job: The full job record returned by the server (BK_BATCH wrapper),
            including AWS Batch job ID, state, and the linked task ID. Call
            ``.task_id()`` on the result to obtain a ``TaskID`` for use with
            ``client.task_info(task_id)``.

        Raises:
            RuntimeError: If the server rejects the request.
        """
        ...

    def jobs(self, name: Optional[str] = None) -> List[Job]:
        """
        List job (app-run) entries visible to the authenticated user.

        Args:
            name (Optional[str]): Optional substring filter applied
                client-side against each job's ``job_name``.

        Returns:
            List[Job]: Jobs visible to the current user.

        Raises:
            RuntimeError: If the server returns an error.
        """
        ...

    def job_stop(self, task_id: TaskUID) -> None:
        """
        Request that a running job task be stopped.

        Args:
            task_id (Union[TaskID, int, str]): The task ID of the job to stop
                (from ``job_run`` or ``jobs``).

        Raises:
            RuntimeError: If the server rejects the request.
        """
        ...

def coco_to_arrow(
    coco_path: Union[str, Path],
    output_path: Union[str, Path],
    include_masks: bool = True,
    group: Optional[str] = None,
    progress: Optional[Progress] = None,
    images_dir: Optional[Union[str, Path]] = None,
    link_images: bool = False,
    rle_to_polygon: bool = False,
) -> int:
    """
    Convert COCO annotations to an offline EdgeFirst dataset.

    A JSON file or ZIP produces one group when ``group`` is supplied. A
    standard extracted COCO directory discovers all ``instances_*.json``
    files and combines inferred groups such as ``train`` and ``val`` into one
    output. The ``.arrow`` or ``.parquet`` output extension selects the
    storage format.

    When ``images_dir`` is set, referenced images are staged in the sibling
    directory named after ``output_path``; ``link_images=True`` uses symlinks
    on Unix.

    COCO crowd annotations (``iscrowd: 1``) are written with ``ignore`` set
    to true, keeping their label and index; the deprecated ``iscrowd`` column
    is written as a mirror of ``ignore``.

    Polygon segmentation is written to the ``polygon`` column and RLE
    segmentation (plain or compressed) as lossless 1-bit masks in the
    ``mask`` column. ``rle_to_polygon=True`` traces RLE to polygon contours
    instead, which is lossy.

    Returns:
        Number of EdgeFirst rows written, including placeholder rows for
        unannotated images.
    """
    ...

def visdrone_to_arrow(
    split_dirs: Sequence[Union[str, Path]],
    output_path: Union[str, Path],
    group: Optional[str] = None,
    progress: Optional[Progress] = None,
    stage_images: bool = False,
    link_images: bool = False,
    keep_ignored: bool = False,
) -> int:
    """
    Convert VisDrone2019 DET and VID splits to an offline EdgeFirst dataset.

    Each entry of ``split_dirs`` is an extracted split directory. The group
    is inferred from a directory name ending in ``-train``, ``-val``,
    ``-test-dev`` or ``-test-challenge`` unless ``group`` is given.
    Categories 1–10 get ``label_index`` 0–9. Categories 0 (ignored regions)
    and 11 (others) are dropped unless ``keep_ignored`` is true, in which
    case they are written without a label and flagged ``ignore`` and
    ``exclude``. ``truncation`` and ``occlusion`` become columns. VID rows
    carry ``frame`` and ``object_id`` (``<seq>/<target_id>``).

    Returns:
        Number of rows written, including placeholder rows for images and
        frames without kept boxes.
    """
    ...

def ade20k_to_arrow(
    root: Union[str, Path],
    output_path: Union[str, Path],
    group: Optional[str] = None,
    progress: Optional[Progress] = None,
    stage_images: bool = False,
    link_images: bool = False,
) -> int:
    """
    Convert ADE20K (ADEChallengeData2016) to an offline EdgeFirst dataset.

    ``root`` holds ``objectInfo150.txt``, ``images/`` and ``annotations/``.
    Each image becomes one row whose ``mask`` is its label PNG, unchanged,
    with no label or geometry. Pixel values are positions in the file's
    ``labels`` metadata, ``["unlabeled", "wall", ...]``; ``ignore_index``
    is ``"0"`` and ``mask_interpretation`` is ``"class_index"``.
    ``training`` becomes group ``train`` and ``validation`` group ``val``;
    ``group`` converts only one of them.

    Returns:
        Number of rows written, one per image.
    """
    ...

def arrow_to_coco(
    arrow_path: Union[str, Path],
    output_path: Union[str, Path],
    include_masks: bool = True,
    groups: List[str] = [],
    progress: Optional[Progress] = None,
) -> int:
    """
    Convert an EdgeFirst Arrow IPC or Parquet dataset to COCO JSON.

    COCO ``iscrowd`` is written from the ``ignore`` column (falling back to a
    legacy ``iscrowd`` column). Rows flagged ``exclude``, and ``ignore`` rows
    without a label, have no COCO equivalent: they are skipped with one
    logged warning, and ``exclude`` rows create no category. COCO
    ``category_id`` is taken from ``label_index`` when present, so a dataset
    indexed from 0 (such as a default VisDrone conversion) produces
    ``category_id`` 0.

    Raster masks follow the file's ``mask_interpretation``: ``binary``,
    ``confidence`` and ``sigmoid`` masks are thresholded at half range;
    ``class_index`` masks are never binarized, so semantic label maps are
    skipped with one logged warning; ``logits`` masks are skipped. Invalid
    file metadata raises an error.

    Args:
        groups: Optional group filter, for example ``["train", "val"]``.

    Returns:
        Number of COCO annotations written; skipped rows are not counted.
    """
    ...

class DatasetMetadata:
    """
    File-level metadata of an EdgeFirst dataset file, parsed and validated.

    Returned by :func:`read_dataset_metadata`.
    """

    @property
    def schema_version(self) -> Optional[str]:
        """``schema_version``, e.g. ``"2026.10"``; ``None`` for legacy files."""
        ...
    @property
    def labels(self) -> Optional[List[str]]:
        """Ordered class names; for class-index masks pixel value ``i`` is ``labels[i]``."""
        ...
    @property
    def ignore_index(self) -> Optional[int]:
        """Position in ``labels`` whose pixels are don't-care."""
        ...
    @property
    def mask_interpretation(self) -> str:
        """
        Meaning of raster mask pixel values: ``"binary"`` (the default when
        the key is absent), ``"class_index"``, ``"confidence"``,
        ``"sigmoid"`` or ``"logits"``.
        """
        ...
    @property
    def category_metadata(self) -> Optional[Dict[str, Any]]:
        """Per-label reference data keyed by label name."""
        ...
    @property
    def extra(self) -> Dict[str, str]:
        """Every other metadata key, unchanged."""
        ...

def read_dataset_metadata(path: Union[str, Path]) -> DatasetMetadata:
    """
    Read and validate the file-level metadata of an EdgeFirst dataset file
    (``.arrow``, ``.ipc`` or ``.parquet``) without decoding its rows.

    Raises:
        ValueError: The metadata is invalid, for example ``labels`` is not a
            JSON array of strings, ``ignore_index`` is not a position within
            ``labels``, or ``mask_interpretation`` is unknown or is
            ``class_index`` without ``labels``.

    Examples:
        >>> import edgefirst_client as ec
        >>> meta = ec.read_dataset_metadata("ade20k/ade20k.arrow")
        >>> meta.labels[meta.ignore_index]
        'unlabeled'
    """
    ...

def version() -> str:
    """
    Get the version of the edgefirst_client library.

    Returns:
        The version string (e.g., "0.3.0").

    Examples:
        >>> import edgefirst_client as ec
        >>> print(ec.version())
        0.3.0
    """
    ...

def is_polars_enabled() -> bool:
    """
    Check if the Polars feature is enabled in this build.

    The Polars feature enables DataFrame support for annotations and
    other data structures. It is enabled at compile time with the
    'polars' feature flag.

    Returns:
        True if Polars support is compiled in, False otherwise.

    Examples:
        >>> import edgefirst_client as ec
        >>> if ec.is_polars_enabled():
        ...     df = client.samples_dataframe(dataset_id)
        ... else:
        ...     annotations = client.annotations(annotation_set_id)
    """
    ...

def sequence_uuid(dataset_id: DatasetUID, sequence_name: str) -> str:
    """
    The sequence UUID of a sequence name in a dataset.

    Derived from the dataset ID and the name, so every upload of the same
    sequence name to the same dataset joins one Studio sequence, while the
    same name in another dataset is a different sequence.
    ``populate_samples`` gives this UUID to samples whose sequence the
    dataset does not have yet.

    Args:
        dataset_id: The dataset, as a ``DatasetID`` or a ``"ds-..."`` string.
        sequence_name: The sequence name.

    Returns:
        str: The sequence UUID.

    Example:
        >>> sequence_uuid("ds-1", "seqA")
        '8882ff41-caf7-512e-b999-970290aa1bd1'
    """
    ...

def collect_labels_from_samples(
    samples: List[Sample],
) -> Tuple[List[str], List[Optional[int]]]:
    """
    Collect parallel label name/index arrays from samples, for use with
    ``Client.add_labels(dataset_id, names, indices)``.

    Annotations flagged ``ignore`` or ``exclude`` are skipped, matching what
    ``populate_samples`` uploads, so labels used only by flagged annotations
    are not collected.

    Args:
        samples: Samples whose annotations should be scanned for labels.

    Returns:
        Tuple[List[str], List[Optional[int]]]: Parallel label names and
            their (possibly absent) source indices.

    Raises:
        Error: If the same label name maps to conflicting indices.

    Example:
        >>> names, indices = collect_labels_from_samples(samples)
        >>> client.add_labels(dataset_id, names, indices)
    """
    ...
