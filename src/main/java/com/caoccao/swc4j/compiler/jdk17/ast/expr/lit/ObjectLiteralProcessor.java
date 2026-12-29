/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */


package com.caoccao.swc4j.compiler.jdk17.ast.expr.lit;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstGetterProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstMethodProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSetterProp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropName;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropOrSpread;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.*;

/**
 * Generates object literals.
 * <p>
 * An object literal is a {@link LinkedHashMap}, whose keys and values have the declared types of the record. If the
 * target is an interface of the program, the literal is an instance of a class that is generated for it.
 */
public final class ObjectLiteralProcessor extends BaseAstProcessor<Swc4jAstObjectLit> {
    // ACC_PUBLIC | ACC_FINAL | ACC_SUPER | ACC_SYNTHETIC
    private static final int INSTANCE_ACCESS_FLAGS = 0x1031;

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ObjectLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isSymbolExpression(ISwc4jAstExpr expr) {
        if (expr instanceof Swc4jAstIdent ident) {
            return "Symbol".equals(ident.getSym());
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr) {
            // Symbol.iterator, Symbol.asyncIterator, etc.
            return isSymbolExpression(memberExpr.getObj());
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            // Symbol("key")
            return callExpr.getCallee() instanceof ISwc4jAstExpr calleeExpr && isSymbolExpression(calleeExpr);
        }
        return false;
    }

    /**
     * Check that the type of a key matches the declared one. A numeric literal is a string if there is no declaration.
     */
    private void checkKey(ISwc4jAst ast, String name, String actualType, String keyType)
            throws Swc4jByteCodeCompilerException {
        boolean isNumeric = isNumeric(actualType) && isNumeric(keyType);
        if (!isNumeric && !ArithmeticUtils.isErased(compiler, actualType)
                && !TypeResolver.isAssignable(actualType, keyType)) {
            throw getMismatchException(ast, "Key", name, keyType, actualType);
        }
    }

    /**
     * Check that an object can be spread. The members of a list or a string are not supported.
     */
    private void checkSpreadExpression(Swc4jAstSpreadElement spreadElement, GenericTypeInfo genericTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getTypeResolver().inferTypeFromExpr(spreadElement.getExpr());
        if (type != null && !ArithmeticUtils.isErased(compiler, type)
                && !ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), spreadElement,
                    "The spread source in an object literal must be a Map, but its type is "
                            + TypeConversionUtils.descriptorToTypeName(type));
        }
        GenericTypeInfo sourceTypeInfo = genericTypeInfo == null
                ? null : compiler.getTypeResolver().inferGenericTypeInfo(spreadElement.getExpr());
        if (sourceTypeInfo != null && sourceTypeInfo.isRecord()) {
            checkSpreadTypes(spreadElement, genericTypeInfo, sourceTypeInfo);
        }
    }

    private void checkSpreadTypes(
            Swc4jAstSpreadElement spreadElement, GenericTypeInfo targetTypeInfo, GenericTypeInfo sourceTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String kind = "key";
        String targetType = TypeConversionUtils.getWrapperType(targetTypeInfo.keyType());
        String sourceType = TypeConversionUtils.getWrapperType(sourceTypeInfo.keyType());
        if (ClassHierarchyUtils.isAssignable(compiler, sourceType, targetType)) {
            GenericTypeInfo.ElementType targetValueType = targetTypeInfo.getElementType();
            GenericTypeInfo.ElementType sourceValueType = sourceTypeInfo.getElementType();
            if (targetValueType.genericTypeInfo() != null && sourceValueType.genericTypeInfo() != null
                    && targetValueType.genericTypeInfo().isRecord() && sourceValueType.genericTypeInfo().isRecord()) {
                checkSpreadTypes(spreadElement, targetValueType.genericTypeInfo(), sourceValueType.genericTypeInfo());
                return;
            }
            kind = "value";
            targetType = targetValueType.getBoxedType();
            sourceType = sourceValueType.getBoxedType();
            if (ClassHierarchyUtils.isAssignable(compiler, sourceType, targetType)) {
                return;
            }
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), spreadElement,
                "Spread source has incompatible " + kind + " type: expected "
                        + TypeConversionUtils.descriptorToTypeName(targetType) + ", got "
                        + TypeConversionUtils.descriptorToTypeName(sourceType));
    }

    /**
     * Find a member of an interface that has to have a value.
     */
    private String findMissingMember(JavaTypeInfo typeInfo, Set<String> names) {
        Set<MethodInfo> accessors = new HashSet<>();
        for (Map.Entry<String, PropertyInfo> entry : typeInfo.getProperties().entrySet()) {
            MethodInfo getter = entry.getValue().getter();
            accessors.add(getter);
            accessors.add(entry.getValue().setter());
            if (getter != null && !typeInfo.isOptionalMethod(getter) && !names.contains(entry.getKey())) {
                return entry.getKey();
            }
        }
        for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
            if (!names.contains(entry.getKey()) && entry.getValue().stream().anyMatch(methodInfo ->
                    methodInfo.isAbstract() && !accessors.contains(methodInfo)
                            && !typeInfo.isOptionalMethod(methodInfo))) {
                return entry.getKey();
            }
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            String name = findMissingMember(parentTypeInfo, names);
            if (name != null) {
                return name;
            }
        }
        return null;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectLit objectLit,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        GenericTypeInfo genericTypeInfo = returnTypeInfo == null || returnTypeInfo.genericTypeInfo() == null
                || !returnTypeInfo.genericTypeInfo().isRecord() ? null : returnTypeInfo.genericTypeInfo();
        String keyType = genericTypeInfo == null
                ? ConstantJavaType.LJAVA_LANG_STRING : genericTypeInfo.keyType();
        GenericTypeInfo.ElementType valueType = genericTypeInfo == null ? null : genericTypeInfo.getElementType();
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP));
        code.dup();
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                checkSpreadExpression(spreadElement, genericTypeInfo);
                code.dup();
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, spreadElement.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                code.invokestatic(cp.addMethodRef(
                        ObjectApiUtils.class.getName().replace('.', '/'),
                        "copyMembers", "(Ljava/util/Map;Ljava/lang/Object;)V"));
                continue;
            }
            code.dup();
            String name;
            ISwc4jAstExpr valueExpr;
            if (prop instanceof Swc4jAstKeyValueProp keyValueProp) {
                name = generateKey(code, classWriter, keyValueProp.getKey(), genericTypeInfo == null, keyType);
                valueExpr = keyValueProp.getValue();
            } else if (prop instanceof Swc4jAstIdent ident) {
                name = ident.getSym();
                checkKey(ident, name, ConstantJavaType.LJAVA_LANG_STRING, keyType);
                code.ldc(cp.addString(name));
                valueExpr = ident;
            } else {
                throw getUnsupportedException(prop);
            }
            if (valueType != null && !isConvertibleValue(valueExpr, valueType)) {
                throw getMismatchException(valueExpr, "Property", name, valueType.type(),
                        compiler.getTypeResolver().inferTypeFromExpr(valueExpr));
            }
            compiler.getExpressionProcessor().generateElement(code, classWriter, valueExpr, valueType);
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP, ConstantJavaMethod.METHOD_PUT,
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
            code.pop();
        }
    }

    /**
     * Generate an instance of an interface of the program. The class of the instance has a field for each property.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param objectLit   the object literal
     * @param targetType  the type of the interface
     * @throws Swc4jByteCodeCompilerException if the literal does not match the interface
     */
    public void generateInstance(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstObjectLit objectLit, String targetType)
            throws Swc4jByteCodeCompilerException {
        String interfaceName = TypeConversionUtils.descriptorToInternalName(targetType);
        JavaTypeInfo interfaceInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(interfaceName);
        Map<String, InstanceMember> members = getInstanceMembers(objectLit, interfaceInfo, true);
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        String className = compiler.getMemory().getUniqueClassName(
                (currentClass == null ? "" : currentClass) + "$Object$");
        JavaTypeInfo typeInfo = new JavaTypeInfo(className, "", className);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.addParentTypeInfo(interfaceInfo);
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(className, typeInfo);
        ClassWriter instanceWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        instanceWriter.setAccessFlags(INSTANCE_ACCESS_FLAGS);
        instanceWriter.addInterface(interfaceName);
        instanceWriter.joinNest(classWriter);
        members.forEach((name, member) -> {
            FieldInfo fieldInfo = new FieldInfo(JvmNameUtils.encode(name), member.type.type(), false);
            typeInfo.addField(name, fieldInfo);
            instanceWriter.addField(MethodGenerationUtils.ACC_PUBLIC, fieldInfo.name(), fieldInfo.descriptor());
        });
        CodeBuilder constructorCode = new CodeBuilder();
        constructorCode.aload(0);
        constructorCode.invokespecial(instanceWriter.getConstantPool().addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        constructorCode.returnVoid();
        MethodGenerationUtils.addMethod(compiler, instanceWriter, constructorCode, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V, objectLit, null);
        compiler.getMemory().pushCompilationContext(false);
        try {
            new BridgeMethodProcessor(compiler).generate(instanceWriter, objectLit, false, typeInfo);
            compiler.getMemory().addByteCode(className, instanceWriter.toByteArray(), objectLit);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit,
                    "Failed to generate the class of an object literal: " + e.getMessage(), e);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(className));
        code.dup();
        code.invokespecial(cp.addMethodRef(className, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        for (Map.Entry<String, InstanceMember> entry : members.entrySet()) {
            FieldInfo fieldInfo = typeInfo.getField(entry.getKey());
            code.dup();
            compiler.getExpressionProcessor().generateValue(code, classWriter, entry.getValue().expr,
                    fieldInfo.descriptor(), entry.getValue().type.genericTypeInfo());
            code.putfield(cp.addFieldRef(className, fieldInfo.name(), fieldInfo.descriptor()));
        }
    }

    /**
     * Generate a key.
     *
     * @return the name for messages
     */
    private String generateKey(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstPropName key, boolean isUntyped, String keyType)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        ISwc4jAstExpr keyExpr = key instanceof Swc4jAstComputedPropName computedPropName
                ? computedPropName.getExpr() : key instanceof Swc4jAstNumber number ? number : null;
        String name = AstUtils.extractPropertyName(key);
        if (keyExpr == null) {
            checkKey(key, name, ConstantJavaType.LJAVA_LANG_STRING, keyType);
            code.ldc(cp.addString(name));
            return name;
        }
        if (isSymbolExpression(keyExpr)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), key,
                    "Symbol keys are not supported in object literals. "
                            + "Java Map keys must be Objects with proper equals()/hashCode() implementations. "
                            + "JavaScript Symbols have no equivalent in Java. "
                            + "Consider using string keys instead.");
        }
        if (isUntyped) {
            if (name != null) {
                code.ldc(cp.addString(name));
            } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(
                    compiler.getTypeResolver().inferTypeFromExpr(keyExpr))) {
                compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
            } else {
                // The keys of an object are strings
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, keyExpr, ConstantJavaType.LJAVA_LANG_OBJECT);
                code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_VALUE_OF,
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_STRING));
            }
            return name;
        }
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(keyExpr);
        checkKey(key, name == null ? AstUtils.getSourceText(compiler, keyExpr) : name,
                key instanceof Swc4jAstNumber ? TypeConversionUtils.getWrapperType(actualType) : actualType, keyType);
        compiler.getExpressionProcessor().generateElement(
                code, classWriter, keyExpr, new GenericTypeInfo.ElementType(keyType, null));
        return name;
    }

    /**
     * Get the values of the members of an instance.
     *
     * @param isRequired true to report a mismatch, false to return null
     */
    private Map<String, InstanceMember> getInstanceMembers(
            Swc4jAstObjectLit objectLit, JavaTypeInfo interfaceInfo, boolean isRequired)
            throws Swc4jByteCodeCompilerException {
        Map<String, InstanceMember> members = new LinkedHashMap<>();
        String message = null;
        ISwc4jAst ast = objectLit;
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            ast = prop;
            String name = prop instanceof Swc4jAstKeyValueProp keyValueProp
                    ? AstUtils.extractPropertyName(keyValueProp.getKey())
                    : prop instanceof Swc4jAstIdent ident ? ident.getSym() : null;
            GenericTypeInfo.ElementType type = name == null ? null : getMemberType(prop, interfaceInfo, name);
            if (type == null) {
                message = name == null
                        ? "Only properties with constant names are supported in an object literal for the interface "
                        + interfaceInfo.getAlias()
                        : "The interface " + interfaceInfo.getAlias() + " has no property " + name;
                break;
            }
            InstanceMember member = new InstanceMember(
                    prop instanceof Swc4jAstKeyValueProp keyValueProp ? keyValueProp.getValue() : (Swc4jAstIdent) prop,
                    type);
            if (!isRequired && !isConvertibleValue(member.expr, type)) {
                return null;
            }
            members.put(name, member);
        }
        if (message == null) {
            String missingName = findMissingMember(interfaceInfo, members.keySet());
            if (missingName != null) {
                ast = objectLit;
                message = "The property " + missingName + " of the interface " + interfaceInfo.getAlias()
                        + " is missing";
            }
        }
        if (message != null && isRequired) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast, message);
        }
        return message == null ? members : null;
    }

    /**
     * Get the type of a member, which is a functional interface for a method.
     */
    private GenericTypeInfo.ElementType getMemberType(ISwc4jAst ast, JavaTypeInfo interfaceInfo, String name)
            throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedProperty property = compiler.getMemberResolver().findAccessibleProperty(
                ast, interfaceInfo.getInternalName(), name, null);
        if (property != null) {
            MethodInfo getter = property.propertyInfo().getter();
            return getter != null
                    ? new GenericTypeInfo.ElementType(getter.returnType(), getter.signature().returnTypeInfo())
                    : new GenericTypeInfo.ElementType(ScoreUtils.parseParameterDescriptors(
                    property.propertyInfo().setter().descriptor()).get(0), null);
        }
        List<MethodInfo> methodInfos = compiler.getMemberResolver()
                .getMethods(interfaceInfo.getInternalName(), name).stream()
                .map(MemberResolver.ResolvedMethod::methodInfo).filter(MethodInfo::isAbstract).toList();
        if (methodInfos.size() != 1) {
            return null;
        }
        MethodInfo methodInfo = methodInfos.get(0);
        return new GenericTypeInfo.ElementType(compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()),
                methodInfo.returnType(), methodInfo.isVarArgs()), null);
    }

    private Swc4jByteCodeCompilerException getMismatchException(
            ISwc4jAst ast, String kind, String name, String expectedType, String actualType) {
        return new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                kind + " '" + name + "' has type " + TypeConversionUtils.descriptorToTypeName(actualType)
                        + ", but Record requires " + TypeConversionUtils.descriptorToTypeName(expectedType));
    }

    private Swc4jByteCodeCompilerException getUnsupportedException(ISwc4jAstPropOrSpread prop) {
        String message;
        if (prop instanceof Swc4jAstMethodProp) {
            message = "Method properties are not supported in object literals. "
                    + "Object literals compile to LinkedHashMap which cannot store executable methods. "
                    + "Consider using a class with methods instead.";
        } else if (prop instanceof Swc4jAstGetterProp) {
            message = "Getter properties are not supported in object literals. "
                    + "LinkedHashMap cannot implement property descriptors. "
                    + "Consider storing the computed value directly or using a class with getter methods.";
        } else if (prop instanceof Swc4jAstSetterProp) {
            message = "Setter properties are not supported in object literals. "
                    + "LinkedHashMap cannot implement property descriptors. "
                    + "Consider using a class with setter methods instead.";
        } else {
            message = "Unsupported property in an object literal: " + prop.getType().name();
        }
        return new Swc4jByteCodeCompilerException(getSourceCode(), prop, message);
    }

    /**
     * Check if a value can be stored with a declared type. A value with an unknown type is converted at runtime.
     */
    private boolean isConvertibleValue(ISwc4jAstExpr expr, GenericTypeInfo.ElementType elementType)
            throws Swc4jByteCodeCompilerException {
        String type = elementType.type();
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return actualType == null || CodeBuilder.TYPE_NULL.equals(actualType)
                || compiler.getTypeResolver().isUndefined(expr)
                || compiler.getFunctionTypeResolver().findReference(expr) != null
                || ArithmeticUtils.isErased(compiler, actualType)
                || LiteralUtils.isConvertible(compiler, expr, type)
                || TypeResolver.isAssignable(actualType, type)
                || compiler.getMemberResolver().isConvertible(actualType, type);
    }

    /**
     * Check if an object literal can be an instance of a type. This selects between the overloads of a method.
     *
     * @param objectLit the object literal
     * @param type      the type descriptor
     * @return true : the type is an interface of the program and the literal has its members, false : otherwise
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved
     */
    public boolean isInstance(Swc4jAstObjectLit objectLit, String type) throws Swc4jByteCodeCompilerException {
        return isInstanceType(type) && getInstanceMembers(objectLit,
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                        TypeConversionUtils.descriptorToInternalName(type)), false) != null;
    }

    /**
     * Check if an object literal can be generated as an instance of a type.
     *
     * @param type the type descriptor
     * @return true : the type is an interface of the program, false : otherwise
     */
    public boolean isInstanceType(String type) {
        if (!TypeConversionUtils.isObjectDescriptor(type)) {
            return false;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() && typeInfo.isInterface();
    }

    private boolean isNumeric(String type) {
        return type != null && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type));
    }

    private record InstanceMember(ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) {
    }
}
